import { assistantFetchHeaders } from '../stream';
import { type Joined, openLine } from './voice-line';

/** A sentence takes about six seconds. */
const OVER_AFTER_MS = 20_000;

/** Why a voice was not heard: its service refused the key, or anything else. */
export type Unheard = 'key' | 'failed';

type Told = { playing: () => void; ended: (unheard: Unheard | null) => void };

/** ASST-C11: says one sentence in `voice`. Returns how to stop it; `ended` is told once, unless it was stopped. */
export function playVoice(voice: string, { playing, ended }: Told): () => void {
    const sound = new MediaStream();
    const speaker = new Audio();
    speaker.srcObject = sound;
    // Asked for within the press, which is when a browser allows sound.
    void speaker.play().catch(() => null);

    let over = false;
    let unheard: Unheard = 'failed';
    const stop = () => {
        over = true;
        clearTimeout(timer);
        line.close();
        speaker.pause();
        speaker.srcObject = null;
    };
    const finish = (why: Unheard | null) => {
        if (over) return;
        stop();
        ended(why);
    };
    const timer = setTimeout(() => finish('failed'), OVER_AFTER_MS);

    const dial = async (offer: string) => {
        const res = await fetch('/admin/assistant/voice-previews', {
            method: 'POST',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ voice, offer }),
        });
        if (res.ok) return (await res.json()) as Joined;
        const { code } = (await res.json().catch(() => ({}))) as { code?: string };
        if (code === 'call_key_refused') unheard = 'key';
        throw new Error('refused');
    };
    const { line, joined } = openLine({
        mic: null,
        dial,
        sound: (stream) => {
            for (const track of stream.getTracks()) sound.addTrack(track);
        },
        on: (event) => {
            if (event.type === 'speaking') {
                if (event.on) playing();
                else finish(null);
            }
            if (event.type === 'lost' || (event.type === 'answered' && !event.ok)) finish('failed');
        },
    });
    joined.catch(() => finish(unheard));

    return stop;
}
