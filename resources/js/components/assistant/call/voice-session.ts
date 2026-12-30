import { assistantFetchHeaders } from '../stream';
import type { AssistantProposalView, CallLine, TurnView } from '../types';
import type { CallProblem, CallState } from './VoiceCallScreen';

const REPORT_EVERY_MS = 15_000;
const CONNECT_WITHIN_MS = 15_000;
/** A short drop, as between two Wi-Fi points, heals by itself. */
const HEAL_WITHIN_MS = 4_000;
const RETRY_AFTER_MS = 2_000;
const MAX_RETRIES = 4;
/** How long the words of a "yes" may take to arrive after the voice acted on their sound. */
const WORDS_WITHIN_MS = 3_000;
/** The browser drops what a closing page sends beyond 64 KB. The server then has all but the last few seconds. */
const MAX_PARTING_CHARS = 20_000;

type Usage = {
    text_in: number;
    text_cached: number;
    audio_in: number;
    audio_cached: number;
    text_out: number;
    audio_out: number;
};

type Tokens = { text_tokens?: number; audio_tokens?: number };

/** The events of OpenAI's Realtime API that a call acts on, with only the fields it reads. */
type VoiceEvent = {
    type: string;
    item_id?: string;
    delta?: string;
    transcript?: string;
    response?: {
        status?: string;
        output?: { type: string; call_id?: string; name?: string; arguments?: string }[];
        usage?: {
            input_token_details?: Tokens & { cached_tokens_details?: Tokens };
            output_token_details?: Tokens;
        };
    };
};

type Line = CallLine & { id: string; done: boolean };

type Connection = { call_id: string; answer: string; events: object[] };

type ToolAnswer = { output: string; turn: TurnView; applied: AssistantProposalView | null };

export type Ended = { turn: TurnView | null; thread_title: string };

export type CallView = { state: CallState; problem: CallProblem | null; lines: CallLine[] };

type Options = {
    /** The saved chat the call belongs to, stored now if it is a new one. */
    thread: () => Promise<string | null>;
    /** The changes waiting on screen. */
    shown: () => string[];
    changed: (view: CallView) => void;
    /** The call's place in its chat, as records are read and changes proposed. */
    found: (threadId: string, turn: TurnView) => void;
    applied: (proposal: AssistantProposalView) => void;
    ended: (threadId: string, ended: Ended) => void;
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function problemOf(status: number, code: string | undefined): CallProblem {
    if (code === 'assistant_budget_reached') return 'limit';
    return status === 403 ? 'off' : 'unreachable';
}

/**
 * ASST-C07: one voice call. The sound goes straight to OpenAI; whatever the voice wants to read or change goes to our
 * server, which decides.
 */
export class VoiceSession {
    private mic: MediaStream | null = null;
    private peer: RTCPeerConnection | null = null;
    private channel: RTCDataChannel | null = null;
    private readonly speaker = new Audio();
    private context: AudioContext | null = null;
    private heard: AnalyserNode | null = null;
    private spoken: AnalyserNode | null = null;
    private wakeLock: WakeLockSentinel | null = null;

    private state: CallState = 'connecting';
    private problem: CallProblem | null = null;
    private readonly lines: Line[] = [];
    private readonly usage: Usage = {
        text_in: 0,
        text_cached: 0,
        audio_in: 0,
        audio_cached: 0,
        text_out: 0,
        audio_out: 0,
    };

    private threadId: string | null = null;
    private callId: string | null = null;
    private closing = false;
    private saving: Promise<void> | null = null;
    private reporting = false;
    private retries = 0;
    private timers: ReturnType<typeof setTimeout>[] = [];
    private reporter: ReturnType<typeof setInterval> | null = null;

    private muted = false;
    private paused = false;
    /** The voice is composing or saying an answer. */
    private answering = false;
    /** An answer is owed once the one under way is over. */
    private owed = false;
    /** How many lines there were when the newest change came on screen: a yes counts from there. */
    private askedAt = 0;
    private proposed = 0;

    constructor(private readonly options: Options) {
        this.speaker.autoplay = true;
    }

    async start(): Promise<void> {
        try {
            this.mic = await navigator.mediaDevices.getUserMedia({
                audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
            });
        } catch {
            this.fail('microphone');
            return;
        }
        if (this.closing) {
            this.release();
            return;
        }
        this.applyMute();
        this.context = new AudioContext();
        this.heard = this.listenTo(this.mic);

        this.threadId = await this.options.thread();
        if (this.closing) {
            this.release();
            return;
        }
        if (!this.threadId) {
            this.fail('unreachable');
            return;
        }
        await this.connect(`threads/${this.threadId}/calls`);
        void navigator.wakeLock
            ?.request('screen')
            .then((lock) => {
                if (this.closing) void lock.release();
                else this.wakeLock = lock;
            })
            .catch(() => null);
    }

    /** How loud the one talking is, 0 to 1. */
    level(): number {
        const source = this.state === 'speaking' ? this.spoken : this.heard;
        if (!source) return 0;
        const wave = new Float32Array(source.fftSize);
        source.getFloatTimeDomainData(wave);
        const power = wave.reduce((sum, sample) => sum + sample * sample, 0) / wave.length;
        return Math.min(1, Math.sqrt(power) * 5);
    }

    mute(muted: boolean): void {
        this.muted = muted;
        this.applyMute();
    }

    /** ASST-C10: a call is heard only while its page is in sight. */
    pause(paused: boolean): void {
        this.paused = paused;
        this.speaker.muted = paused;
        this.applyMute();
        if (paused) {
            this.interrupt();
            void this.report(true);
        }
    }

    interrupt(): void {
        if (this.answering) this.send({ type: 'response.cancel' });
        this.send({ type: 'output_audio_buffer.clear' });
        if (this.state === 'speaking') this.become('listening');
    }

    /** Ends the call and saves it. Resolves once its card is in the chat. */
    end(): Promise<void> {
        if (this.saving) return this.saving;
        this.release();
        this.saving = this.save();
        return this.saving;
    }

    private async save(): Promise<void> {
        const { callId, threadId } = this;
        if (!callId || !threadId) return;
        const report = JSON.stringify({ report: this.sofar() });
        const res = await fetch(`/api/v1/assistant/calls/${callId}`, {
            method: 'DELETE',
            headers: assistantFetchHeaders(),
            body: report.length > MAX_PARTING_CHARS ? '{}' : report,
            // The page may be on its way out.
            keepalive: true,
        }).catch(() => null);
        // Without an answer the server ends the call itself, from the last report.
        if (res?.ok) this.options.ended(threadId, (await res.json()) as Ended);
    }

    private sofar() {
        const lines = this.lines.map(({ who, text }) => ({ who, text })).filter((line) => line.text.trim());
        return { lines, usage: this.usage };
    }

    private async connect(path: string): Promise<void> {
        const peer = new RTCPeerConnection();
        this.peer = peer;
        for (const track of this.mic?.getTracks() ?? []) peer.addTrack(track, this.mic!);
        peer.ontrack = ({ streams }) => {
            this.speaker.srcObject = streams[0];
            this.spoken = this.listenTo(streams[0]);
        };
        const channel = peer.createDataChannel('oai-events');
        this.channel = channel;
        channel.onmessage = ({ data }) => this.receive(JSON.parse(data as string) as VoiceEvent);

        const again = this.callId !== null;
        const current = () => !this.closing && this.peer === peer;
        const giveUp = () => {
            if (!current()) return;
            if (again) void this.reconnect();
            else this.fail('unreachable');
        };
        this.later(CONNECT_WITHIN_MS, () => {
            if (channel.readyState !== 'open') giveUp();
        });

        try {
            await peer.setLocalDescription(await peer.createOffer());
            const res = await fetch(`/api/v1/assistant/${path}`, {
                method: 'POST',
                headers: assistantFetchHeaders(),
                body: JSON.stringify({
                    offer: peer.localDescription?.sdp,
                    ...(again && { report: this.sofar() }),
                }),
            });
            if (!res.ok) {
                const { code } = (await res.json().catch(() => ({}))) as { code?: string };
                if (!current()) return;
                const problem = problemOf(res.status, code);
                if (again && res.status >= 500) giveUp();
                else this.fail(again && problem === 'unreachable' ? 'connection' : problem);
                return;
            }
            const { call_id, answer, events } = (await res.json()) as Connection;
            this.callId = call_id;
            if (!current()) {
                // Left while the call was being opened.
                if (this.closing) await this.save();
                return;
            }
            channel.onopen = () => {
                for (const event of events) this.send(event);
                this.retries = 0;
                this.answering = false;
                this.become('listening');
            };
            peer.onconnectionstatechange = () => {
                if (!current()) return;
                if (peer.connectionState === 'failed' || peer.connectionState === 'closed') void this.reconnect();
                if (peer.connectionState === 'connected' && this.state === 'reconnecting') this.become('listening');
                if (peer.connectionState === 'disconnected') {
                    this.become('reconnecting');
                    this.later(HEAL_WITHIN_MS, () => {
                        if (current() && peer.connectionState === 'disconnected') void this.reconnect();
                    });
                }
            };
            await peer.setRemoteDescription({ type: 'answer', sdp: answer });
            this.reporter ??= setInterval(() => void this.report(), REPORT_EVERY_MS);
        } catch {
            giveUp();
        }
    }

    private async reconnect(): Promise<void> {
        this.hangUp();
        this.become('reconnecting');
        this.retries += 1;
        if (this.retries > MAX_RETRIES) {
            this.fail('connection');
            return;
        }
        if (this.retries > 1) await wait(RETRY_AFTER_MS);
        if (!this.closing) await this.connect(`calls/${this.callId}/connection`);
    }

    /** ASST-C09, ASST-C10: tells the server the call goes on, and hears whether it may. */
    private async report(parting = false): Promise<void> {
        if (!this.callId || this.reporting || this.closing) return;
        this.reporting = true;
        const res = await fetch(`/api/v1/assistant/calls/${this.callId}`, {
            method: 'PATCH',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ report: this.sofar() }),
            keepalive: parting && JSON.stringify(this.sofar()).length <= MAX_PARTING_CHARS,
        }).catch(() => null);
        this.reporting = false;
        if (!res || res.ok) return;
        const { code } = (await res.json().catch(() => ({}))) as { code?: string };
        const problem = problemOf(res.status, code);
        if (problem !== 'unreachable') this.fail(problem);
        else if (res.status === 410) this.fail('connection');
    }

    private receive(event: VoiceEvent): void {
        if (this.closing) return;
        const id = event.item_id ?? '';
        switch (event.type) {
            case 'input_audio_buffer.speech_started':
                this.become('listening');
                break;
            case 'input_audio_buffer.committed':
                // Its words come later, often after the answer began.
                this.line(id, 'user');
                this.become('thinking');
                break;
            case 'conversation.item.input_audio_transcription.completed':
                Object.assign(this.line(id, 'user'), { text: event.transcript ?? '', done: true });
                this.show();
                break;
            case 'conversation.item.input_audio_transcription.failed':
                this.line(id, 'user').done = true;
                break;
            case 'response.output_audio_transcript.delta':
                this.line(id, 'assistant').text += event.delta ?? '';
                this.show();
                break;
            case 'response.output_audio_transcript.done':
                Object.assign(this.line(id, 'assistant'), { text: event.transcript ?? '', done: true });
                this.show();
                break;
            case 'response.created':
                this.answering = true;
                if (this.state !== 'speaking') this.become('thinking');
                break;
            case 'output_audio_buffer.started':
                this.become('speaking');
                break;
            case 'output_audio_buffer.stopped':
            case 'output_audio_buffer.cleared':
                if (this.state === 'speaking') this.become(this.answering ? 'thinking' : 'listening');
                break;
            case 'response.done':
                this.answered(event.response);
                break;
        }
    }

    private answered(response: VoiceEvent['response']): void {
        this.answering = false;
        const { input_token_details: read, output_token_details: wrote } = response?.usage ?? {};
        this.usage.text_in += read?.text_tokens ?? 0;
        this.usage.audio_in += read?.audio_tokens ?? 0;
        this.usage.text_cached += read?.cached_tokens_details?.text_tokens ?? 0;
        this.usage.audio_cached += read?.cached_tokens_details?.audio_tokens ?? 0;
        this.usage.text_out += wrote?.text_tokens ?? 0;
        this.usage.audio_out += wrote?.audio_tokens ?? 0;

        const calls = response?.status === 'completed' ? (response.output ?? []) : [];
        const tools = calls.filter((item) => item.type === 'function_call');
        if (tools.length > 0) void this.runTools(tools);
        else if (this.owed) this.askForAnswer();
        else if (this.state === 'thinking') this.become('listening');
    }

    private async runTools(tools: { call_id?: string; name?: string; arguments?: string }[]): Promise<void> {
        for (const { call_id = '', name = '', arguments: args = '{}' } of tools) {
            const output = await this.runTool(call_id, name, args);
            if (this.closing) return;
            this.send({
                type: 'conversation.item.create',
                item: { type: 'function_call_output', call_id, output },
            });
        }
        this.askForAnswer();
    }

    private async runTool(id: string, name: string, args: string): Promise<string> {
        const failed = 'The tool could not be reached. Say so, and offer to try again.';
        const said = name === 'apply_proposal' ? await this.lastWords() : '';
        const res = await fetch(`/api/v1/assistant/calls/${this.callId}/tools`, {
            method: 'POST',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ id, name, arguments: args, said, shown: this.options.shown() }),
        }).catch(() => null);
        if (!res?.ok) return failed;
        const answer = (await res.json().catch(() => null)) as ToolAnswer | null;
        if (!answer || !this.threadId) return failed;

        const proposed = answer.turn.proposals?.length ?? 0;
        if (proposed > this.proposed) this.askedAt = this.lines.length;
        this.proposed = proposed;
        this.options.found(this.threadId, answer.turn);
        if (answer.applied) this.options.applied(answer.applied);
        return answer.output;
    }

    /** ASST-C05: the last thing the member said since the change came on screen. */
    private async lastWords(): Promise<string> {
        const last = () => this.lines.slice(this.askedAt).findLast((line) => line.who === 'user');
        for (let waited = 0; waited < WORDS_WITHIN_MS && last()?.done === false; waited += 100) await wait(100);
        return last()?.text ?? '';
    }

    private askForAnswer(): void {
        // The voice refuses a second answer beside the first.
        this.owed = this.answering;
        if (!this.owed) this.send({ type: 'response.create' });
    }

    private line(id: string, who: CallLine['who']): Line {
        const known = this.lines.find((line) => line.id === id);
        if (known) return known;
        const line: Line = { id, who, text: '', done: false };
        this.lines.push(line);
        return line;
    }

    private send(event: object): void {
        if (this.channel?.readyState === 'open') this.channel.send(JSON.stringify(event));
    }

    private become(state: CallState): void {
        this.state = state;
        this.show();
    }

    private show(): void {
        if (this.closing && !this.problem) return;
        this.options.changed({ state: this.state, problem: this.problem, lines: this.sofar().lines });
    }

    private fail(problem: CallProblem): void {
        // Why the server ended a call says more than the lost connection that follows from it.
        if (this.closing && this.problem !== 'connection') return;
        this.problem = problem;
        void this.end();
        this.show();
    }

    private later(ms: number, run: () => void): void {
        this.timers.push(setTimeout(run, ms));
    }

    private listenTo(stream: MediaStream): AnalyserNode | null {
        if (!this.context) return null;
        const analyser = this.context.createAnalyser();
        analyser.fftSize = 256;
        this.context.createMediaStreamSource(stream).connect(analyser);
        return analyser;
    }

    private applyMute(): void {
        for (const track of this.mic?.getAudioTracks() ?? []) track.enabled = !this.muted && !this.paused;
    }

    private hangUp(): void {
        const { peer, channel } = this;
        this.peer = null;
        this.channel = null;
        channel?.close();
        peer?.close();
        this.speaker.srcObject = null;
        this.spoken = null;
    }

    private release(): void {
        this.closing = true;
        this.hangUp();
        for (const timer of this.timers) clearTimeout(timer);
        if (this.reporter) clearInterval(this.reporter);
        for (const track of this.mic?.getTracks() ?? []) track.stop();
        this.mic = null;
        this.heard = null;
        void this.context?.close();
        this.context = null;
        void this.wakeLock?.release();
        this.wakeLock = null;
    }
}
