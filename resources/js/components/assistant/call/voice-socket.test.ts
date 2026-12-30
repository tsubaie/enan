import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import type { LineEvent } from './dialects';
import { openSocket } from './voice-socket';

class FakeSocket {
    static OPEN = 1;
    static last: FakeSocket;
    readyState = 1;
    sent: Record<string, unknown>[] = [];
    onopen: (() => void) | null = null;
    onmessage: ((event: { data: string }) => void) | null = null;
    onclose: (() => void) | null = null;
    close = vi.fn();
    constructor(
        readonly url: string,
        readonly protocols: string[],
    ) {
        FakeSocket.last = this;
    }
    send(data: string) {
        this.sent.push(JSON.parse(data) as Record<string, unknown>);
    }
}

class FakeSource {
    static all: FakeSource[] = [];
    buffer: { duration: number } | null = null;
    onended: (() => void) | null = null;
    at = 0;
    connect = vi.fn();
    stop = vi.fn();
    start(at: number) {
        this.at = at;
        FakeSource.all.push(this);
    }
}

const clock = { now: 10 };
const samples: Float32Array[] = [];
const told: LineEvent[] = [];

beforeEach(() => {
    clock.now = 10;
    FakeSource.all = [];
    samples.length = 0;
    told.length = 0;
    vi.stubGlobal('WebSocket', FakeSocket);
    vi.stubGlobal(
        'AudioContext',
        class {
            get currentTime() {
                return clock.now;
            }
            createMediaStreamDestination = () => ({ stream: 'voice' });
            createBufferSource = () => new FakeSource();
            createBuffer = (_: number, length: number, rate: number) => ({
                duration: length / rate,
                copyToChannel: (data: Float32Array) => samples.push(data),
            });
            close = () => Promise.resolve();
        },
    );
});
afterEach(() => vi.unstubAllGlobals());

const connect = () => {
    const open = vi.fn();
    const sound = vi.fn();
    const carrier = openSocket({ url: 'wss://voice.test', pass: 'a-pass' }, null, {
        open,
        sound,
        on: (event) => told.push(event),
        read: () => {},
    });
    FakeSocket.last.onopen?.();
    return { carrier, open, sound };
};
const say = (event: object) => FakeSocket.last.onmessage?.({ data: JSON.stringify(event) });
/** A second of sound: the loudest there is, then its opposite. */
const second = () => {
    const bytes = new Uint8Array(48_000);
    bytes.set([0xff, 0x7f, 0x00, 0x80]);
    return btoa(String.fromCharCode(...bytes.subarray(0, 4)) + '\0'.repeat(bytes.length - 4));
};
const sound = (id = 'a') => say({ type: 'response.output_audio.delta', item_id: id, delta: second() });

test('ASST-C07: the voice of a WebSocket is played in order, and a gap in it is not its end', () => {
    const { open, sound: heard } = connect();
    expect(FakeSocket.last.protocols).toEqual(['realtime', 'openai-insecure-api-key.a-pass']);
    expect(open).toHaveBeenCalled();
    expect(heard).toHaveBeenCalledWith('voice');

    sound();
    sound();
    expect(samples[0][0]).toBeCloseTo(1, 3);
    expect(samples[0][1]).toBe(-1);
    expect(FakeSource.all[1].at).toBeCloseTo(FakeSource.all[0].at + 1);
    expect(told).toEqual([{ type: 'speaking', on: true }]);

    for (const source of FakeSource.all) source.onended?.();
    expect(told).toHaveLength(1);
    sound();
    say({ type: 'response.done' });
    expect(told).toHaveLength(1);
    FakeSource.all[2].onended?.();
    expect(told).toEqual([
        { type: 'speaking', on: true },
        { type: 'speaking', on: false },
    ]);
});

test('ASST-C03: speaking over it stops the sound, and says how much of it was heard', () => {
    connect();
    sound();
    clock.now = FakeSource.all[0].at + 0.4;
    say({ type: 'input_audio_buffer.speech_started' });
    expect(FakeSource.all[0].stop).toHaveBeenCalled();
    expect(FakeSocket.last.sent).toEqual([
        { type: 'conversation.item.truncate', item_id: 'a', content_index: 0, audio_end_ms: 400 },
    ]);
    expect(told.at(-1)).toEqual({ type: 'speaking', on: false });
});

test('ASST-C10: a WebSocket that closes by itself is a lost line, and one that is hung up is not', () => {
    const { carrier } = connect();
    FakeSocket.last.onclose?.();
    expect(told).toEqual([{ type: 'lost' }]);
    carrier.close();
    expect(FakeSocket.last.close).toHaveBeenCalled();
    expect(FakeSocket.last.onclose).toBeNull();
});
