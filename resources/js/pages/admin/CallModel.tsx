import { LoaderCircle, Play, Square } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { playVoice, type Unheard } from '@/components/assistant/call/voice-preview';
import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';
import { cn } from '@/lib/cn';

import type { Save } from './setting-controls';
import { settingOf, type Setting } from './types';

const PROVIDERS = [
    {
        id: 'openai',
        name: 'OpenAI',
        models: [
            { id: 'gpt-realtime-2.1', name: 'GPT-Realtime 2.1', hint: 'callModelFull' },
            { id: 'gpt-realtime-2.1-mini', name: 'GPT-Realtime 2.1 mini', hint: 'callModelMini' },
        ],
    },
    {
        id: 'elevenlabs',
        name: 'ElevenLabs',
        models: [
            { id: 'eleven_realtime_v1_max', name: 'Eleven Realtime v1 Max', hint: 'callModelElevenMax' },
            { id: 'eleven_realtime_v1_mini', name: 'Eleven Realtime v1 Mini', hint: 'callModelElevenMini' },
        ],
    },
    {
        id: 'gemini',
        name: 'Google Gemini',
        models: [{ id: 'gemini-live-1', name: 'Gemini Live 1', hint: 'callModelGemini' }],
    },
] as const;
/** The ones OpenAI finds the best. */
const RECOMMENDED = ['marin', 'cedar'];
/** ElevenLabs may list a hundred. */
const SHOWN = 12;

export type CallVoice = { id: string; name: string; note: string };

type Playing = { voice: string; heard: boolean };

/** ASST-C01, ASST-C11: what calls are held with, and a voice to hear before choosing it. */
export function CallModel({
    settings,
    connected,
    voices,
    save,
    disabled,
}: {
    settings: Setting[];
    /** The voice services the workspace has a key for. */
    connected: string[];
    /** The voices of the chosen model, once its service has listed them. */
    voices?: CallVoice[];
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const savedModel = settingOf(settings, 'ai.assistant_call_model').value;
    const provider = PROVIDERS.find(({ models }) => models.some((each) => each.id === savedModel)) ?? PROVIDERS[0];
    const model = provider.models.find((each) => each.id === savedModel) ?? provider.models[0];
    const ready = connected.includes(provider.id);
    const savedVoice = settingOf(settings, 'ai.assistant_call_voice').value;
    const chosen = voices?.find(({ id }) => id === savedVoice) ?? voices?.[0];

    const [all, setAll] = useState(false);
    // The chosen one is in sight wherever it stands in the list.
    const shown = voices?.filter((voice, at) => all || at < SHOWN || voice === chosen) ?? [];
    const [playing, setPlaying] = useState<Playing | null>(null);
    const [failed, setFailed] = useState<Unheard | null>(null);
    const stop = useRef<(() => void) | null>(null);
    useEffect(() => () => stop.current?.(), []);

    const preview = (voice: string) => {
        stop.current?.();
        stop.current = null;
        setFailed(null);
        if (playing?.voice === voice) {
            setPlaying(null);
            return;
        }
        setPlaying({ voice, heard: false });
        stop.current = playVoice(voice, {
            playing: () => setPlaying({ voice, heard: true }),
            ended: (unheard) => {
                setPlaying(null);
                setFailed(unheard);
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
                            {PROVIDERS.map(({ id, name, models }) => (
                                <SelectGroup
                                    key={id}
                                    label={connected.includes(id) ? name : t('callProviderOff', { name })}
                                >
                                    {models.map((each) => (
                                        <SelectItem key={each.id} value={each.id} disabled={!connected.includes(id)}>
                                            <bdi>{each.name}</bdi>
                                        </SelectItem>
                                    ))}
                                </SelectGroup>
                            ))}
                        </SelectContent>
                    </Select>
                )}
            </Field>
            <p className="-mt-2 text-xs leading-relaxed text-text-muted">{t(model.hint)}</p>

            {ready && (
                <div className="grid gap-2">
                    <p id="call-voice" className="text-sm font-medium">
                        {t('callVoice')}
                    </p>
                    {!voices && (
                        <p role="status" className="flex items-center gap-2 text-sm text-text-muted">
                            <LoaderCircle
                                className="size-4 animate-spin motion-reduce:animate-none"
                                aria-hidden={true}
                            />
                            {t('callVoicesLoading')}
                        </p>
                    )}
                    {voices?.length === 0 && <p className="text-sm text-text-muted">{t('callVoicesNone')}</p>}
                    <div
                        role="radiogroup"
                        aria-labelledby="call-voice"
                        className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,11rem),1fr))] gap-2"
                    >
                        {shown.map((voice) => {
                            const active = voice === chosen;
                            const { id, name } = voice;
                            const mine = playing?.voice === id ? playing : null;
                            const note = RECOMMENDED.includes(id) ? t('callVoiceRecommended') : voice.note;
                            return (
                                <div
                                    key={id}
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
                                        onClick={() => save({ key: 'ai.assistant_call_voice', value: id })}
                                        className="grid min-h-12 min-w-0 flex-1 cursor-pointer content-center rounded-xl py-1.5 ps-3.5 text-start outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-60"
                                    >
                                        <span className="text-sm font-medium">
                                            <bdi>{name}</bdi>
                                        </span>
                                        {note && (
                                            <span className="text-xs text-text-muted">
                                                <bdi>{note}</bdi>
                                            </span>
                                        )}
                                    </button>
                                    <button
                                        type="button"
                                        aria-label={t(mine ? 'callVoiceStop' : 'callVoicePlay', { name })}
                                        onClick={() => preview(id)}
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
                    {voices && voices.length > SHOWN && (
                        <Button
                            type="button"
                            variant="ghost"
                            className="justify-self-start"
                            onClick={() => setAll(!all)}
                        >
                            {all ? t('callVoicesFewer') : t('callVoicesAll', { count: voices.length })}
                        </Button>
                    )}
                    {failed && (
                        <p role="alert" className="text-xs text-danger">
                            {t(failed === 'key' ? 'callVoiceKey' : 'callVoiceFailed')}
                        </p>
                    )}
                    <p className="text-xs leading-relaxed text-text-muted">{t('callVoiceHint')}</p>
                    {provider.id === 'elevenlabs' && (
                        <p className="text-xs leading-relaxed text-text-muted">{t('callVoicesEleven')}</p>
                    )}
                </div>
            )}
        </div>
    );
}
