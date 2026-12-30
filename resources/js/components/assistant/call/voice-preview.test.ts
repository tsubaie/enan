import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { playVoice } from './voice-preview';

const channel = {
    onopen: null as (() => void) | null,
    onmessage: null as ((event: { data: string }) => void) | null,
    readyState: 'open',
    send: vi.fn(),
    close: vi.fn(),
};
const close = vi.fn();
const addTransceiver = vi.fn();
const request = vi.fn<(url: string, init: RequestInit) => Promise<Response>>();
const told = { playing: vi.fn(), ended: vi.fn() };

class FakePeer {
    localDescription = { sdp: 'offer' };
    addTransceiver = addTransceiver;
    close = close;
    createDataChannel = () => channel;
    createOffer = () => Promise.resolve({});
    setLocalDescription = () => Promise.resolve();
    setRemoteDescription = () => {
        channel.onopen?.();
        return Promise.resolve();
    };
}

beforeEach(() => {
    vi.stubGlobal('RTCPeerConnection', FakePeer);
    vi.stubGlobal('MediaStream', class {});
    vi.stubGlobal(
        'Audio',
        class {
            play = () => Promise.resolve();
            pause = () => {};
        },
    );
    vi.stubGlobal('fetch', request);
    request.mockResolvedValue(
        new Response(JSON.stringify({ provider: 'openai', answer: 'answer', events: [{ type: 'response.create' }] })),
    );
});
afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
});

const say = (event: object) => channel.onmessage?.({ data: JSON.stringify(event) });

test('ASST-C11: a voice says its sentence without a microphone, and the session ends with it', async () => {
    playVoice('coral', told);
    expect(addTransceiver).toHaveBeenCalledWith('audio', { direction: 'recvonly' });
    await vi.waitFor(() => expect(channel.send).toHaveBeenCalledWith('{"type":"response.create"}'));
    expect(JSON.parse(request.mock.calls[0][1].body as string)).toEqual({ voice: 'coral', offer: 'offer' });

    say({ type: 'output_audio_buffer.started' });
    expect(told.playing).toHaveBeenCalled();
    // The words are ready before they are all heard.
    say({ type: 'response.done', response: { status: 'completed' } });
    expect(close).not.toHaveBeenCalled();
    say({ type: 'output_audio_buffer.stopped' });
    expect(close).toHaveBeenCalledTimes(1);
    expect(told.ended).toHaveBeenCalledWith(null);
});

test('ASST-C11: a voice that cannot be played says so, and one that was stopped does not', async () => {
    request.mockResolvedValue(new Response('{}', { status: 502 }));
    playVoice('coral', told);
    await vi.waitFor(() => expect(told.ended).toHaveBeenCalledWith('failed'));

    request.mockResolvedValue(new Response('{"code":"call_key_refused"}', { status: 502 }));
    playVoice('coral', told);
    await vi.waitFor(() => expect(told.ended).toHaveBeenLastCalledWith('key'));

    told.ended.mockClear();
    playVoice('coral', told)();
    await new Promise((resolve) => setTimeout(resolve));
    expect(told.ended).not.toHaveBeenCalled();
});
