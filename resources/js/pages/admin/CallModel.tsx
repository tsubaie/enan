import { LoaderCircle, Play, Square } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { playVoice } from '@/components/assistant/call/voice-preview';
import { Field } from '@/components/Field';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';
import { cn } from '@/lib/cn';

import type { Save } from './setting-controls';
import { settingOf, type Setting } from './types';

const MODELS = [
    { id: 'gpt-realtime-2.1', name: 'GPT-Realtime 2.1', hint: 'callModelFull' },
    { id: 'gpt-realtime-2.1-mini', name: 'GPT-Realtime 2.1 mini', hint: 'callModelMini' },
] as const;
const VOICES = ['marin', 'cedar', 'alloy', 'ash', 'ballad', 'coral', 'echo', 'sage', 'shimmer', 'verse'];
/** The ones OpenAI finds the best. */
const RECOMMENDED = ['marin', 'cedar'];

type Playing = { voice: string; heard: boolean };

/** ASST-C01, ASST-C11: what calls are held with, and a voice to hear before choosing it. */
export function CallModel({ settings, save, disabled }: { settings: Setting[]; save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const savedModel = settingOf(settings, 'ai.assistant_call_model').value;
    const model = MODELS.find((each) => each.id === savedModel) ?? MODELS[0];
    const savedVoice = settingOf(settings, 'ai.assistant_call_voice').value;
    const chosen = VOICES.find((each) => each === savedVoice) ?? VOICES[0];

    const [playing, setPlaying] = useState<Playing | null>(null);
    const [failed, setFailed] = useState(false);
    const stop = useRef<(() => void) | null>(null);
    useEffect(() => () => stop.current?.(), []);

    const preview = (voice: string) => {
        stop.current?.();
        stop.current = null;
        setFailed(false);
        if (playing?.voice === voice) {
            setPlaying(null);
            return;
        }
        setPlaying({ voice, heard: false });
        stop.current = playVoice(voice, {
            playing: () => setPlaying({ voice, heard: true }),
            ended: (heard) => {
                setPlaying(null);
                setFailed(!heard);
            },
        });
    };

    return (
        <div className="grid gap-4 border-t border-border/50 pt-3">
            <Field label={t('callModel')}>
                {(control) => (
                    <Select
                        value={model.id}
                        disabled={disabled}
                        onValueChange={(value) => value && save({ key: 'ai.assistant_call_model', value })}
                    >
                        <SelectTrigger id={control.id}>
                            <SelectValue>
                                <bdi>{model.name}</bdi>
                            </SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            {MODELS.map((each) => (
                                <SelectItem key={each.id} value={each.id}>
                                    <bdi>{each.name}</bdi>
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                )}
            </Field>
            <p className="-mt-2 text-xs leading-relaxed text-text-muted">{t(model.hint)}</p>

            <div className="grid gap-2">
                <p id="call-voice" className="text-sm font-medium">
                    {t('callVoice')}
                </p>
                <div
                    role="radiogroup"
                    aria-labelledby="call-voice"
                    className="grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-2"
                >
                    {VOICES.map((voice) => {
                        const active = voice === chosen;
                        const mine = playing?.voice === voice ? playing : null;
                        const name = voice[0].toUpperCase() + voice.slice(1);
                        return (
                            <div
                                key={voice}
                                className={cn(
                                    'flex items-center rounded-xl border transition-colors',
                                    active ? 'border-accent bg-accent/10' : 'border-border/60 hover:border-border',
                                )}
                            >
                                <button
                                    type="button"
                                    role="radio"
                                    aria-checked={active}
                                    disabled={disabled}
                                    onClick={() => save({ key: 'ai.assistant_call_voice', value: voice })}
                                    className="grid min-h-12 min-w-0 flex-1 cursor-pointer content-center rounded-xl ps-3.5 text-start outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-60"
                                >
                                    <span className="text-sm font-medium">
                                        <bdi>{name}</bdi>
                                    </span>
                                    {RECOMMENDED.includes(voice) && (
                                        <span className="text-xs text-text-muted">{t('callVoiceRecommended')}</span>
                                    )}
                                </button>
                                <button
                                    type="button"
                                    aria-label={t(mine ? 'callVoiceStop' : 'callVoicePlay', { name })}
                                    onClick={() => preview(voice)}
                                    className="press-wash grid size-11 shrink-0 cursor-pointer place-items-center rounded-full text-accent outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                                >
                                    {!mine ? (
                                        <Play className="size-4 fill-current" aria-hidden={true} />
                                    ) : mine.heard ? (
                                        <Square className="size-3.5 fill-current" aria-hidden={true} />
                                    ) : (
                                        <LoaderCircle
                                            className="size-4 animate-spin motion-reduce:animate-none"
                                            aria-hidden={true}
                                        />
                                    )}
                                </button>
                            </div>
                        );
                    })}
                </div>
                {failed && (
                    <p role="alert" className="text-xs text-danger">
                        {t('callVoiceFailed')}
                    </p>
                )}
                <p className="text-xs leading-relaxed text-text-muted">{t('callVoiceHint')}</p>
            </div>
        </div>
    );
}
