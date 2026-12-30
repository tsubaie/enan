import { type Dialect, geminiDialect, type LineEvent, openAiDialect, type Tool } from './dialects';

/** What the server answers a browser that wants to talk. */
export type Joined = { provider: 'openai' | 'gemini'; answer: string; events: object[] };

type Ends = {
    /** The microphone. Without one the line only listens. */
    mic: MediaStream | null;
    /** Asks the server to open the call for this browser's offer. Nothing when it is no longer wanted. */
    dial: (offer: string) => Promise<Joined | null>;
    /** The voice, once it can be heard. */
    sound: (stream: MediaStream) => void;
    on: (event: LineEvent) => void;
};

export interface Line {
    /** Hands the voice what its tool found. */
    answer(tool: Tool, output: string): void;
    /** Whether the voice waits to be told to go on after its tools. */
    readonly waits: boolean;
    goOn(): void;
    interrupt(answering: boolean): void;
    close(): void;
}

/**
 * ASST-C07: a line between this browser and the voice service the workspace chose. Which one that is, the server says
 * with its answer. Rejects when the server refuses.
 */
export function openLine({ mic, dial, sound, on }: Ends): { line: Line; joined: Promise<void> } {
    const peer = new RTCPeerConnection();
    let dialect: Dialect = openAiDialect();
    let voice: MediaStreamTrack | null = null;
    let hushed = false;
    let answering = false;
    let sounding = false;
    let closed = false;

    const tell = (event: LineEvent) => {
        if (closed) return;
        if (event.type === 'answering') answering = true;
        if (event.type === 'answered') answering = false;
        if (event.type === 'speaking') sounding = event.on;
        // Hushed until the next thing is said to it, or the answer that was cut off is over and its sound too.
        if (hushed && (event.type === 'hearing' || (!answering && !sounding))) {
            hushed = false;
            if (voice) voice.enabled = true;
        }
        // Nobody hears it speak.
        if (hushed && event.type === 'speaking' && event.on) return;
        on(event);
    };
    const read = (text: string) => {
        for (const event of dialect.read(JSON.parse(text) as never)) tell(event);
    };

    for (const track of mic?.getTracks() ?? []) peer.addTrack(track, mic!);
    // Only listens: no microphone is asked for.
    if (!mic) peer.addTransceiver('audio', { direction: 'recvonly' });
    peer.ontrack = ({ track, streams }) => {
        voice = track;
        sound(streams[0]);
    };
    const channel = peer.createDataChannel('oai-events');
    channel.onmessage = ({ data }) => read(data as string);
    // Gemini answers on a channel of its own, in bytes.
    peer.ondatachannel = ({ channel: theirs }) => {
        theirs.binaryType = 'arraybuffer';
        theirs.onmessage = ({ data }) =>
            read(typeof data === 'string' ? data : new TextDecoder().decode(data as ArrayBuffer));
    };
    peer.onconnectionstatechange = () => {
        if (peer.connectionState === 'failed' || peer.connectionState === 'closed') tell({ type: 'lost' });
        if (peer.connectionState === 'disconnected') tell({ type: 'shaky' });
        if (peer.connectionState === 'connected') tell({ type: 'steady' });
    };
    const send = (event: object) => {
        if (channel.readyState === 'open') channel.send(JSON.stringify(event));
    };

    const join = async () => {
        await peer.setLocalDescription(await peer.createOffer());
        const joined = await dial(peer.localDescription?.sdp ?? '');
        if (!joined || closed) return;

        const open = () => {
            tell({ type: 'open' });
            for (const event of joined.events) send(event);
        };
        if (joined.provider === 'gemini') {
            const gemini = geminiDialect();
            dialect = {
                ...gemini,
                read: (event) => {
                    const events = gemini.read(event);
                    if (!events.some(({ type }) => type === 'open')) return events;
                    open();
                    return [];
                },
            };
        } else {
            channel.onopen = open;
        }
        await peer.setRemoteDescription({ type: 'answer', sdp: joined.answer });
    };

    return {
        joined: join(),
        line: {
            answer: (tool, output) => send(dialect.toolAnswer(tool, output)),
            get waits() {
                return dialect.goOn !== null;
            },
            goOn: () => {
                if (dialect.goOn) send(dialect.goOn);
            },
            interrupt: (busy) => {
                const events = dialect.interrupt(busy);
                for (const event of events) send(event);
                // One that cannot be told to stop is not heard instead.
                if (events.length === 0 && busy) {
                    hushed = true;
                    if (voice) voice.enabled = false;
                }
            },
            close: () => {
                if (closed) return;
                closed = true;
                peer.onconnectionstatechange = null;
                channel.close();
                peer.close();
            },
        },
    };
}
