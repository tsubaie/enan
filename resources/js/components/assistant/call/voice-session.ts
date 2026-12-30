import { assistantFetchHeaders } from '../stream';
import type { AssistantProposalView, CallLine, TurnView } from '../types';
import { type LineEvent, NOTHING_USED, type Tool, type Usage } from './dialects';
import { type Joined, type Line as VoiceLine, openLine } from './voice-line';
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

type Line = CallLine & { id: string; done: boolean };

type Connection = { call_id: string } & Joined;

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

function sum(one: Usage, other: Usage): Usage {
    return {
        text_in: one.text_in + other.text_in,
        text_cached: one.text_cached + other.text_cached,
        audio_in: one.audio_in + other.audio_in,
        audio_cached: one.audio_cached + other.audio_cached,
        text_out: one.text_out + other.text_out,
        audio_out: one.audio_out + other.audio_out,
    };
}

function problemOf(status: number, code: string | undefined): CallProblem {
    if (code === 'assistant_budget_reached') return 'limit';
    return status === 403 ? 'off' : 'unreachable';
}

/**
 * ASST-C07: one voice call. The sound goes straight to the voice service; whatever the voice wants to read or change goes to our
 * server, which decides.
 */
export class VoiceSession {
    private mic: MediaStream | null = null;
    private voice: VoiceLine | null = null;
    private readonly speaker = new Audio();
    private context: AudioContext | null = null;
    private heard: AnalyserNode | null = null;
    private spoken: AnalyserNode | null = null;
    private wakeLock: WakeLockSentinel | null = null;

    private state: CallState = 'connecting';
    private problem: CallProblem | null = null;
    private readonly lines: Line[] = [];
    /** Used by the connections that were lost, and by the one there is. */
    private before: Usage = NOTHING_USED;
    private used: Usage = NOTHING_USED;

    private threadId: string | null = null;
    private callId: string | null = null;
    private closing = false;
    private saving: Promise<void> | null = null;
    private reporting = false;
    /** One tool at a time, so that a later answer never shows less than an earlier one. */
    private work: Promise<void> = Promise.resolve();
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
        this.voice?.interrupt(this.answering || this.state === 'speaking');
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
        return { lines, usage: sum(this.before, this.used) };
    }

    private async connect(path: string): Promise<void> {
        const again = this.callId !== null;
        let open = false;
        const current = () => !this.closing && this.voice === voice;
        const giveUp = () => {
            if (!current()) return;
            if (again || open) void this.reconnect();
            else this.fail('unreachable');
        };
        const dial = async (offer: string): Promise<Joined | null> => {
            const res = await fetch(`/api/v1/assistant/${path}`, {
                method: 'POST',
                headers: assistantFetchHeaders(),
                body: JSON.stringify({ offer, ...(again && { report: this.sofar() }) }),
            });
            if (!res.ok) {
                const { code } = (await res.json().catch(() => ({}))) as { code?: string };
                if (!current()) return null;
                const problem = problemOf(res.status, code);
                if (again && res.status >= 500) giveUp();
                else this.fail(again && problem === 'unreachable' ? 'connection' : problem);
                return null;
            }
            const joined = (await res.json()) as Connection;
            this.callId = joined.call_id;
            if (current()) {
                this.reporter ??= setInterval(() => void this.report(), REPORT_EVERY_MS);
                return joined;
            }
            // Left while the call was being opened.
            if (this.closing) await this.save();
            return null;
        };
        const { line: voice, joined } = openLine({
            mic: this.mic,
            dial,
            sound: (stream) => {
                if (!current()) return;
                this.speaker.srcObject = stream;
                this.spoken = this.listenTo(stream);
            },
            on: (event) => {
                if (!current()) return;
                if (event.type === 'open') open = true;
                if (event.type === 'lost') giveUp();
                else this.receive(event);
            },
        });
        this.voice = voice;
        this.later(CONNECT_WITHIN_MS, () => {
            if (!open) giveUp();
        });
        await joined.catch(giveUp);
    }

    private async reconnect(): Promise<void> {
        this.hangUp();
        this.before = sum(this.before, this.used);
        this.used = NOTHING_USED;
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

    private receive(event: LineEvent): void {
        switch (event.type) {
            case 'open':
                this.retries = 0;
                this.answering = false;
                this.become('listening');
                break;
            case 'shaky': {
                const { voice } = this;
                this.become('reconnecting');
                this.later(HEAL_WITHIN_MS, () => {
                    if (!this.closing && this.voice === voice && this.state === 'reconnecting') void this.reconnect();
                });
                break;
            }
            case 'steady':
                if (this.state === 'reconnecting' && this.retries === 0) this.become('listening');
                break;
            case 'hearing':
                this.become('listening');
                break;
            case 'heard':
                // Its words may come later, often after the answer began.
                this.line(event.id, 'user');
                this.become('thinking');
                break;
            case 'words': {
                const line = this.line(event.id, event.who);
                line.text = event.whole ? event.text : line.text + event.text;
                line.done ||= event.whole;
                this.show();
                break;
            }
            case 'answering':
                this.answering = true;
                if (this.state !== 'speaking') this.become('thinking');
                break;
            case 'speaking':
                if (event.on) this.become('speaking');
                else if (this.state === 'speaking') this.become(this.answering ? 'thinking' : 'listening');
                break;
            case 'spent':
                this.used = event.usage;
                break;
            case 'tool':
                this.queue([event.tool]);
                break;
            case 'answered':
                this.answering = false;
                if (event.tools.length > 0) this.queue(event.tools);
                else if (this.owed) this.askForAnswer();
                else if (this.state === 'thinking') this.become('listening');
                break;
        }
    }

    private queue(tools: Tool[]): void {
        const { voice } = this;
        this.work = this.work.then(() => this.runTools(voice, tools));
    }

    private async runTools(voice: VoiceLine | null, tools: Tool[]): Promise<void> {
        for (const tool of tools) {
            if (this.closing || this.voice !== voice) return;
            const output = await this.runTool(tool);
            if (this.closing || this.voice !== voice) return;
            voice?.answer(tool, output);
        }
        if (voice?.waits) this.askForAnswer();
    }

    private async runTool({ id, name, args }: Tool): Promise<string> {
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
        if (!this.owed) this.voice?.goOn();
    }

    private line(id: string, who: CallLine['who']): Line {
        const known = this.lines.find((line) => line.id === id);
        if (known) return known;
        const line: Line = { id, who, text: '', done: false };
        this.lines.push(line);
        return line;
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
        this.voice?.close();
        this.voice = null;
        // What the lost connection asked for does not hold up the next.
        this.work = Promise.resolve();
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
