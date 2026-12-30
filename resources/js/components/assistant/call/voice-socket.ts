import type { LineEvent } from './dialects';
import type { Carrier } from './voice-line';

const RATE = 24_000;
/** A tenth of a second at a time. */
const CHUNK = RATE / 10;

/** Runs beside the page: brings the microphone down to `RATE`, by averaging, in 16-bit samples. */
const LISTENER = `registerProcessor('listener', class extends AudioWorkletProcessor {
    constructor() {
        super();
        this.chunk = new Int16Array(${CHUNK});
        this.filled = 0;
        this.sum = 0;
        this.count = 0;
        this.due = 0;
    }
    process([input]) {
        for (const sample of input[0] ?? []) {
            this.sum += sample;
            this.count += 1;
            this.due += ${RATE};
            if (this.due < sampleRate) continue;
            this.due -= sampleRate;
            const mean = Math.max(-1, Math.min(1, this.sum / this.count));
            this.chunk[this.filled++] = mean * 32767;
            this.sum = this.count = 0;
            if (this.filled < ${CHUNK}) continue;
            this.port.postMessage(this.chunk.slice());
            this.filled = 0;
        }
        return true;
    }
});`;

type Ends = {
    open: () => void;
    sound: (stream: MediaStream) => void;
    on: (event: LineEvent) => void;
    read: (text: string) => void;
};

type SoundEvent = { type: string; delta?: string; item_id?: string; content_index?: number };

function toBase64(samples: Int16Array): string {
    const bytes = new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);
    let text = '';
    for (const byte of bytes) text += String.fromCharCode(byte);
    return btoa(text);
}

/** 16-bit samples, low byte first. */
function fromBase64(text: string): Float32Array<ArrayBuffer> {
    const bytes = Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
    const view = new DataView(bytes.buffer);
    return Float32Array.from({ length: bytes.length >> 1 }, (_, at) => view.getInt16(at * 2, true) / 32768);
}

/**
 * ASST-C07: ElevenLabs has no WebRTC for this, so the page carries the sound itself, both ways, over a WebSocket. It
 * also tells when the voice is heard, which nobody else knows.
 */
export function openSocket(
    { url, pass }: { url: string; pass: string },
    mic: MediaStream | null,
    { open, sound, on, read }: Ends,
): Carrier {
    const context = new AudioContext();
    const out = context.createMediaStreamDestination();
    sound(out.stream);
    // The pass travels as OpenAI's own clients send theirs: a browser cannot set a header here.
    const socket = new WebSocket(url, ['realtime', `openai-insecure-api-key.${pass}`]);
    const send = (event: object) => {
        if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(event));
    };

    const playing = new Set<AudioBufferSourceNode>();
    /** When what has arrived will have been played. */
    let until = 0;
    let saying: { id: string; part: number; from: number } | null = null;
    /** Whether more of the answer is on its way: silence until then is only a gap. */
    let more = false;

    const play = ({ delta = '', item_id: id = '', content_index: part = 0 }: SoundEvent) => {
        const samples = fromBase64(delta);
        if (samples.length === 0) return;
        const buffer = context.createBuffer(1, samples.length, RATE);
        buffer.copyToChannel(samples, 0);
        const source = context.createBufferSource();
        source.buffer = buffer;
        source.connect(out);
        // A little late rather than in pieces.
        const at = Math.max(until, context.currentTime + 0.05);
        source.start(at);
        until = at + buffer.duration;
        if (!saying) on({ type: 'speaking', on: true });
        if (saying?.id !== id) saying = { id, part, from: at };
        more = true;
        playing.add(source);
        source.onended = () => {
            playing.delete(source);
            rest();
        };
    };
    const rest = () => {
        if (!saying || more || playing.size > 0) return;
        saying = null;
        on({ type: 'speaking', on: false });
    };
    const hush = () => {
        if (!saying) return;
        // So that it knows how much of its answer was heard.
        send({
            type: 'conversation.item.truncate',
            item_id: saying.id,
            content_index: saying.part,
            audio_end_ms: Math.max(0, Math.round((Math.min(context.currentTime, until) - saying.from) * 1000)),
        });
        for (const source of playing) source.stop();
        playing.clear();
        until = 0;
        more = false;
        rest();
    };

    const listen = async () => {
        if (!mic) return;
        const module = URL.createObjectURL(new Blob([LISTENER], { type: 'text/javascript' }));
        await context.audioWorklet.addModule(module);
        URL.revokeObjectURL(module);
        const listener = new AudioWorkletNode(context, 'listener', { numberOfOutputs: 0 });
        listener.port.onmessage = ({ data }) =>
            send({ type: 'input_audio_buffer.append', audio: toBase64(data as Int16Array) });
        context.createMediaStreamSource(mic).connect(listener);
    };

    socket.onopen = () => {
        open();
        // A call that cannot hear is no call.
        listen().catch(() => on({ type: 'lost' }));
    };
    socket.onmessage = ({ data }) => {
        const event = JSON.parse(data as string) as SoundEvent;
        if (event.type === 'response.output_audio.delta') {
            play(event);
            return;
        }
        // Spoken over: what has arrived is not played to the end.
        if (event.type === 'input_audio_buffer.speech_started') hush();
        read(data as string);
        if (event.type === 'response.done') {
            more = false;
            rest();
        }
    };
    socket.onclose = () => on({ type: 'lost' });

    return {
        send: (event) => {
            // The one event of OpenAI's that is about sound held elsewhere.
            if ('type' in event && event.type === 'output_audio_buffer.clear') hush();
            else send(event);
        },
        hush,
        close: () => {
            socket.onclose = null;
            socket.close();
            for (const source of playing) source.stop();
            playing.clear();
            void context.close();
        },
    };
}
