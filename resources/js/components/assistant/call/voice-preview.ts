import { assistantFetchHeaders } from '../stream';

/** A sentence takes about six seconds. */
const OVER_AFTER_MS = 20_000;

type Told = { playing: () => void; ended: (heard: boolean) => void };

/** ASST-C11: says one sentence in `voice`. Returns how to stop it; `ended` is told once, unless it was stopped. */
export function playVoice(voice: string, { playing, ended }: Told): () => void {
    const peer = new RTCPeerConnection();
    const sound = new MediaStream();
    const speaker = new Audio();
    speaker.srcObject = sound;
    // Asked for within the press, which is when a browser allows sound.
    void speaker.play().catch(() => null);

    let over = false;
    const stop = () => {
        over = true;
        clearTimeout(timer);
        peer.close();
        speaker.pause();
        speaker.srcObject = null;
    };
    const finish = (heard: boolean) => {
        if (over) return;
        stop();
        ended(heard);
    };
    const timer = setTimeout(() => finish(false), OVER_AFTER_MS);

    // Only listens: no microphone is asked for.
    peer.addTransceiver('audio', { direction: 'recvonly' });
    peer.ontrack = ({ track }) => sound.addTrack(track);
    const channel = peer.createDataChannel('oai-events');
    channel.onmessage = ({ data }) => {
        const event = JSON.parse(data as string) as { type: string; response?: { status?: string } };
        if (event.type === 'output_audio_buffer.started') playing();
        if (event.type === 'output_audio_buffer.stopped') finish(true);
        if (event.type === 'response.done' && event.response?.status !== 'completed') finish(false);
    };

    const connect = async () => {
        await peer.setLocalDescription(await peer.createOffer());
        const res = await fetch('/admin/assistant/voice-previews', {
            method: 'POST',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ voice, offer: peer.localDescription?.sdp }),
        });
        if (!res.ok) throw new Error('refused');
        const { answer, events } = (await res.json()) as { answer: string; events: object[] };
        if (over) return;
        channel.onopen = () => {
            for (const event of events) channel.send(JSON.stringify(event));
        };
        await peer.setRemoteDescription({ type: 'answer', sdp: answer });
    };
    connect().catch(() => finish(false));

    return stop;
}
