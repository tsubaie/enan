import { RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { ASSISTANT_FACES, AssistantAvatar } from '@/components/assistant/AssistantAvatar';
import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Textarea } from '@/components/Textarea';
import { cn } from '@/lib/cn';

import type { Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

const MAX_NAME_CHARS = 80;
const MAX_PERSONALITY_CHARS = 2000;

const textOf = (settings: Setting[], key: string) => {
    const { value } = settingOf(settings, key);
    return typeof value === 'string' ? value.trim() : '';
};

/** One saved before the present faces reads as the default. */
export const faceOf = (settings: Setting[]) =>
    ASSISTANT_FACES.find((face) => face === settingOf(settings, 'ai.assistant_avatar').value) ?? 'classic';

export const nameOf = (settings: Setting[]) => textOf(settings, 'ai.assistant_name');

/** ASST-B03: how the Assistant looks, what it is called and how it speaks. */
export function AssistantIdentity({
    settings,
    save,
    disabled,
}: {
    settings: Setting[];
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const face = faceOf(settings);
    const savedName = nameOf(settings);
    const custom = textOf(settings, 'ai.assistant_personality');
    const usual = t('assistantPersonalityDefault');
    const savedPersonality = custom || usual;

    const [name, setName] = useState(savedName);
    const [personality, setPersonality] = useState(savedPersonality);
    const typed = personality.trim();

    return (
        <div className={panel}>
            <div className="grid gap-3 p-4">
                <p className="text-sm font-medium">{t('assistantAvatarTitle')}</p>
                <div
                    role="radiogroup"
                    aria-label={t('assistantAvatarTitle')}
                    className="grid grid-cols-4 gap-2 sm:max-w-md"
                >
                    {ASSISTANT_FACES.map((variant) => (
                        <button
                            key={variant}
                            type="button"
                            role="radio"
                            aria-checked={face === variant}
                            disabled={disabled}
                            onClick={() => save({ key: 'ai.assistant_avatar', value: variant })}
                            className={cn(
                                'grid cursor-pointer justify-items-center gap-2 rounded-xl border px-1 py-3 text-xs font-medium transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-60',
                                face === variant
                                    ? 'border-accent bg-accent/10 text-text'
                                    : 'border-transparent text-text-muted hover:bg-text/[0.04] hover:text-text',
                            )}
                        >
                            <AssistantAvatar variant={variant} size="md" />
                            {t(`assistantAvatar_${variant}`)}
                        </button>
                    ))}
                </div>
            </div>

            <div className="grid gap-1.5 p-4">
                <Field label={t('assistantNameLabel')}>
                    {(control) => (
                        <div className="flex items-center gap-2 sm:max-w-md">
                            <Input
                                {...control}
                                dir="auto"
                                maxLength={MAX_NAME_CHARS}
                                value={name}
                                placeholder={t('assistantNamePlaceholder')}
                                className="min-w-0 flex-1"
                                onChange={(event) => setName(event.target.value)}
                            />
                            <Button
                                type="button"
                                variant="outline"
                                disabled={disabled || name.trim() === savedName}
                                onClick={() => save({ key: 'ai.assistant_name', value: name.trim() || null })}
                            >
                                {c('save')}
                            </Button>
                        </div>
                    )}
                </Field>
            </div>

            <div className="grid gap-2 p-4">
                <Field label={t('assistantPersonalityLabel')}>
                    {(control) => (
                        <Textarea
                            {...control}
                            dir="auto"
                            rows={4}
                            maxLength={MAX_PERSONALITY_CHARS}
                            value={personality}
                            placeholder={t('assistantPersonalityPlaceholder')}
                            onChange={(event) => setPersonality(event.target.value)}
                        />
                    )}
                </Field>
                <p className="text-xs leading-relaxed text-text-muted">{t('assistantPersonalityHint')}</p>
                <div className="flex flex-wrap items-center justify-end gap-2">
                    <span dir="ltr" className="me-auto text-xs text-text-muted tabular-nums">
                        {personality.length} / {MAX_PERSONALITY_CHARS}
                    </span>
                    {(custom || typed !== usual) && (
                        <Button
                            type="button"
                            variant="ghost"
                            disabled={disabled}
                            onClick={() => {
                                setPersonality(usual);
                                if (custom) save({ key: 'ai.assistant_personality', value: null });
                            }}
                        >
                            <RotateCcw className="size-3.5" aria-hidden={true} />
                            {t('assistantResetDefault')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="outline"
                        disabled={disabled || typed === savedPersonality}
                        onClick={() => {
                            if (!typed) setPersonality(usual);
                            save({ key: 'ai.assistant_personality', value: !typed || typed === usual ? null : typed });
                        }}
                    >
                        {c('save')}
                    </Button>
                </div>
            </div>
        </div>
    );
}
