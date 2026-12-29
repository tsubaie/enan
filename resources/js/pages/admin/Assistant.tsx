import { Head, Link } from '@inertiajs/react';
import { Check, ChevronDown, ChevronRight, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { AssistantAvatar, type AssistantAvatarStyle } from '@/components/assistant/AssistantAvatar';
import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Textarea } from '@/components/Textarea';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { formatMicros } from '@/lib/format';

import { useSaveSetting, type Save } from './setting-controls';
import { settingOf, type Setting } from './types';

type FeatureBudgetUsage = {
    spent_micros: number;
    reserved_micros: number;
    run_count: number;
    limit_micros: number | null;
    limit_reached: boolean;
};

type AssistantUsage = {
    assistant_chat: FeatureBudgetUsage;
    assistant_voice: FeatureBudgetUsage;
};

type Props = {
    settings: Setting[];
    ai: {
        usage: AssistantUsage;
    };
};

const AVATAR_OPTIONS: AssistantAvatarStyle[] = ['neutral', 'male', 'female'];
const MAX_NAME_CHARS = 80;
const MAX_PERSONALITY_CHARS = 2000;

/**
 * ASST-B03: Dedicated Administration -> Executive Assistant page.
 * Controls independent Text Chat & Live Voice toggles, monthly spending limits,
 * assistant name & personality prompt, and avatar style.
 */
export default function Assistant({ settings, ai }: Props) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const { save, pending, refusal } = useSaveSetting();

    const aiEnabled = settingOf(settings, 'ai.enabled').value === true;
    const chatEnabled = settingOf(settings, 'ai.assistant_chat_enabled').value === true;
    const voiceEnabled = settingOf(settings, 'ai.assistant_voice_enabled').value === true;
    const avatarRaw = settingOf(settings, 'ai.assistant_avatar').value;
    const selectedAvatar: AssistantAvatarStyle = avatarRaw === 'male' || avatarRaw === 'female' ? avatarRaw : 'neutral';

    const defaultPersonality = t('assistantPersonalityDefault');
    const savedName =
        typeof settingOf(settings, 'ai.assistant_name').value === 'string'
            ? (settingOf(settings, 'ai.assistant_name').value as string)
            : '';
    const savedPersonality =
        typeof settingOf(settings, 'ai.assistant_personality').value === 'string'
            ? (settingOf(settings, 'ai.assistant_personality').value as string)
            : '';
    const effectiveSavedPersonality = savedPersonality.trim() || defaultPersonality;

    const [nameDraft, setNameDraft] = useState(savedName);
    const [personalityDraft, setPersonalityDraft] = useState(effectiveSavedPersonality);

    const nameDirty = nameDraft.trim() !== savedName.trim();
    const personalityDirty = personalityDraft.trim() !== effectiveSavedPersonality.trim();
    const personalityModifiedFromDefault =
        Boolean(savedPersonality.trim()) || personalityDraft.trim() !== defaultPersonality.trim();
    const previewName = nameDraft.trim() || c('assistant');

    return (
        <>
            <Head title={t('assistant')} />
            <div className="grid w-full gap-6">
                {refusal}

                {!aiEnabled && (
                    <div
                        role="status"
                        className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-warning/35 bg-warning/10 px-4 py-3 text-sm text-text"
                    >
                        <span>{t('aiAssistantRequiresAi')}</span>
                        <Link href="/admin/ai" className="font-medium text-accent underline-offset-4 hover:underline">
                            {t('assistantOpenAiSettings')}
                        </Link>
                    </div>
                )}

                <RecordSection title={t('aiAssistantTitle')}>
                    <div className="grid gap-3 rounded-2xl border border-border/60 bg-surface/50 p-4">
                        <p className="text-sm text-text-muted">{t('aiAssistantHelp')}</p>
                        <div className="grid gap-3 @lg:grid-cols-2">
                            <CapabilityCard
                                toggleKey="ai.assistant_chat_enabled"
                                capKey="ai.assistant_chat_monthly_budget_micros"
                                label={t('aiAssistantChatToggle')}
                                hint={t('aiAssistantChatHelp')}
                                checked={chatEnabled}
                                capLabel={t('aiAssistantChatCapLabel')}
                                initialCap={settingOf(settings, 'ai.assistant_chat_monthly_budget_micros').value}
                                usage={ai.usage.assistant_chat}
                                save={save}
                                disabled={pending}
                                saveLabel={c('save')}
                            />
                            <CapabilityCard
                                toggleKey="ai.assistant_voice_enabled"
                                capKey="ai.assistant_voice_monthly_budget_micros"
                                label={t('aiAssistantVoiceToggle')}
                                hint={t('aiAssistantVoiceHelp')}
                                checked={voiceEnabled}
                                capLabel={t('aiAssistantVoiceCapLabel')}
                                initialCap={settingOf(settings, 'ai.assistant_voice_monthly_budget_micros').value}
                                usage={ai.usage.assistant_voice}
                                save={save}
                                disabled={pending}
                                saveLabel={c('save')}
                            />
                        </div>
                    </div>
                </RecordSection>

                <RecordSection title={t('assistantIdentityTitle')}>
                    <div className="grid gap-4 rounded-2xl border border-border/60 bg-surface/50 p-4">
                        <p className="text-sm text-text-muted">{t('assistantIdentityHelp')}</p>

                        <div className="grid gap-1.5">
                            <Field label={t('assistantNameLabel')}>
                                {(control) => (
                                    <div className="flex flex-wrap items-center gap-2">
                                        <Input
                                            {...control}
                                            dir="auto"
                                            maxLength={MAX_NAME_CHARS}
                                            value={nameDraft}
                                            placeholder={t('assistantNamePlaceholder')}
                                            className="min-w-0 flex-1"
                                            onChange={(e) => setNameDraft(e.target.value)}
                                        />
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            disabled={pending || !nameDirty}
                                            onClick={() =>
                                                save({
                                                    key: 'ai.assistant_name',
                                                    value: nameDraft.trim() || null,
                                                })
                                            }
                                        >
                                            {c('save')}
                                        </Button>
                                        {savedName && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon-sm"
                                                aria-label={t('resetNamed', { name: t('assistantNameLabel') })}
                                                title={t('reset')}
                                                disabled={pending}
                                                onClick={() => {
                                                    setNameDraft('');
                                                    save({ key: 'ai.assistant_name', value: null });
                                                }}
                                            >
                                                <RotateCcw className="size-4" aria-hidden={true} />
                                            </Button>
                                        )}
                                    </div>
                                )}
                            </Field>
                            <p className="text-xs leading-relaxed text-text-muted">{t('assistantNameHint')}</p>
                        </div>

                        <div className="grid gap-1.5">
                            <Field label={t('assistantPersonalityLabel')}>
                                {(control) => (
                                    <Textarea
                                        {...control}
                                        dir="auto"
                                        rows={4}
                                        maxLength={MAX_PERSONALITY_CHARS}
                                        value={personalityDraft}
                                        placeholder={t('assistantPersonalityPlaceholder')}
                                        onChange={(e) => setPersonalityDraft(e.target.value)}
                                    />
                                )}
                            </Field>
                            <p className="text-xs leading-relaxed text-text-muted">{t('assistantPersonalityHint')}</p>
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <span dir="ltr" className="text-xs text-text-muted tabular-nums">
                                    {personalityDraft.length} / {MAX_PERSONALITY_CHARS}
                                </span>
                                <div className="flex items-center gap-2">
                                    {personalityModifiedFromDefault && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            disabled={pending}
                                            onClick={() => {
                                                setPersonalityDraft(defaultPersonality);
                                                if (savedPersonality.trim()) {
                                                    save({ key: 'ai.assistant_personality', value: null });
                                                }
                                            }}
                                        >
                                            <RotateCcw className="size-3.5" aria-hidden={true} />
                                            {t('assistantResetDefault')}
                                        </Button>
                                    )}
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        disabled={pending || !personalityDirty}
                                        onClick={() => {
                                            const trimmed = personalityDraft.trim();
                                            const nextValue =
                                                !trimmed || trimmed === defaultPersonality.trim() ? null : trimmed;
                                            if (!trimmed) {
                                                setPersonalityDraft(defaultPersonality);
                                            }
                                            save({
                                                key: 'ai.assistant_personality',
                                                value: nextValue,
                                            });
                                        }}
                                    >
                                        {c('save')}
                                    </Button>
                                </div>
                            </div>
                        </div>
                    </div>
                </RecordSection>

                <RecordSection title={t('assistantAvatarTitle')}>
                    <div className="grid gap-4 rounded-2xl border border-border/60 bg-surface/50 p-4">
                        <p className="text-sm text-text-muted">{t('assistantAvatarHelp')}</p>
                        <div
                            role="radiogroup"
                            aria-label={t('assistantAvatarTitle')}
                            className="grid gap-3 sm:grid-cols-3"
                        >
                            {AVATAR_OPTIONS.map((variant) => {
                                const active = selectedAvatar === variant;
                                return (
                                    <button
                                        key={variant}
                                        type="button"
                                        role="radio"
                                        aria-checked={active}
                                        disabled={pending}
                                        onClick={() => save({ key: 'ai.assistant_avatar', value: variant })}
                                        className={cn(
                                            'relative flex cursor-pointer flex-col items-center gap-3 rounded-2xl border p-4 text-center transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-60',
                                            active
                                                ? 'border-accent bg-accent/10 text-text'
                                                : 'border-border/60 bg-surface/40 text-text-muted hover:border-border hover:bg-text/[0.03] hover:text-text',
                                        )}
                                    >
                                        {active && (
                                            <span
                                                aria-hidden={true}
                                                className="absolute end-3 top-3 flex size-5 items-center justify-center rounded-full bg-accent text-on-accent"
                                            >
                                                <Check className="size-3" strokeWidth={2.5} />
                                            </span>
                                        )}
                                        <AssistantAvatar variant={variant} size="lg" className="rounded-full" />
                                        <div className="grid gap-0.5">
                                            <span className="text-sm font-semibold text-text">
                                                {t(`assistantAvatar_${variant}` as never)}
                                            </span>
                                            <span className="text-xs leading-relaxed text-text-muted">
                                                {t(`assistantAvatar_${variant}_hint` as never)}
                                            </span>
                                        </div>
                                    </button>
                                );
                            })}
                        </div>

                        <div className="rounded-xl border border-border/50 bg-bg/50 px-4 py-3.5">
                            <p className="mb-2.5 text-xs font-medium text-text-muted">
                                {t('assistantAvatarPreview')} · <bdi className="text-text">{previewName}</bdi>
                            </p>
                            <div className="flex items-start justify-start gap-3">
                                <div className="flex h-8 shrink-0 items-center">
                                    <AssistantAvatar variant={selectedAvatar} size="sm" />
                                </div>
                                <div className="min-w-0 flex-1 pt-1 text-sm leading-6 text-text">
                                    {t('assistantAvatarPreviewMessage')}
                                </div>
                            </div>
                        </div>
                    </div>
                </RecordSection>
            </div>
        </>
    );
}

function CapabilityCard({
    toggleKey,
    capKey,
    label,
    hint,
    checked,
    capLabel,
    initialCap,
    usage,
    save,
    disabled,
    saveLabel,
}: {
    toggleKey: 'ai.assistant_chat_enabled' | 'ai.assistant_voice_enabled';
    capKey: 'ai.assistant_chat_monthly_budget_micros' | 'ai.assistant_voice_monthly_budget_micros';
    label: string;
    hint: string;
    checked: boolean;
    capLabel: string;
    initialCap: unknown;
    usage: FeatureBudgetUsage;
    save: Save;
    disabled: boolean;
    saveLabel: string;
}) {
    const t = useTranslations('admin');
    const [capOpen, setCapOpen] = useState(false);
    const [capDollars, setCapDollars] = useState(
        typeof initialCap === 'number' ? String(Number((initialCap / 1_000_000).toFixed(2))) : '',
    );
    const [capError, setCapError] = useState<string | undefined>();

    const committed = usage.spent_micros + usage.reserved_micros;

    const handleSaveCap = () => {
        const trimmed = capDollars.trim();
        if (trimmed === '') {
            setCapError(undefined);
            save({ key: capKey, value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setCapError(t('aiBudgetInvalid'));
            return;
        }
        setCapError(undefined);
        save({ key: capKey, value: Math.round(parsed * 1_000_000) });
    };

    return (
        <div className="grid gap-3 rounded-xl border border-border/60 bg-surface/40 p-3.5">
            <label className="flex cursor-pointer items-start justify-between gap-4">
                <span className="grid gap-0.5">
                    <span className="text-sm font-medium text-text">{label}</span>
                    <span className="text-xs leading-relaxed text-text-muted">{hint}</span>
                </span>
                <Checkbox
                    checked={checked}
                    disabled={disabled}
                    aria-label={label}
                    onCheckedChange={(value) => save({ key: toggleKey, value: Boolean(value) })}
                />
            </label>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-text-muted">
                <span>
                    {t('aiAssistantFeatureUsage', {
                        spent: formatMicros(usage.spent_micros),
                        reserved: formatMicros(usage.reserved_micros),
                        runs: usage.run_count,
                    })}
                </span>
                {usage.limit_micros !== null && (
                    <span className={cn('font-medium', usage.limit_reached ? 'text-danger' : 'text-text')}>
                        {formatMicros(committed)} / {formatMicros(usage.limit_micros)}
                    </span>
                )}
            </div>
            {usage.limit_reached && (
                <p role="status" className="text-xs text-danger">
                    {t('aiAssistantFeatureLimitReached')}
                </p>
            )}
            <div>
                <button
                    type="button"
                    aria-expanded={capOpen}
                    onClick={() => setCapOpen((v) => !v)}
                    className="inline-flex items-center gap-1 text-xs font-medium text-text-muted transition-colors hover:text-text"
                >
                    {capOpen ? (
                        <ChevronDown className="size-3.5" aria-hidden={true} />
                    ) : (
                        <ChevronRight className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                    )}
                    {t('aiAssistantChangeCap')}
                </button>
                {capOpen && (
                    <div className="mt-2 flex items-end gap-2">
                        <div className="min-w-0 flex-1">
                            <Field label={capLabel} error={capError}>
                                {(control) => (
                                    <Input
                                        {...control}
                                        dir="ltr"
                                        type="number"
                                        min="0"
                                        max="10000"
                                        step="1"
                                        value={capDollars}
                                        placeholder={t('aiBudgetUnlimited')}
                                        onChange={(e) => {
                                            setCapDollars(e.target.value);
                                            setCapError(undefined);
                                        }}
                                    />
                                )}
                            </Field>
                        </div>
                        <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={handleSaveCap}>
                            {saveLabel}
                        </Button>
                    </div>
                )}
            </div>
        </div>
    );
}

Assistant.layout = adminLayout;
