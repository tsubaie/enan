import { Head, Link } from '@inertiajs/react';
import { Check, ChevronDown, ChevronRight, RotateCcw } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { ASSISTANT_FACES, AssistantAvatar } from '@/components/assistant/AssistantAvatar';
import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Textarea } from '@/components/Textarea';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { formatMicros } from '@/lib/format';

import { AboutMe } from './AboutMe';
import { CallModel, type CallVoice } from './CallModel';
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
    assistant_call: FeatureBudgetUsage;
};

type Props = {
    settings: Setting[];
    /** The signed-in administrator's own, unlike everything else here. */
    about_me?: string | null;
    my_name?: string;
    /** The most one reply can cost, set aside before it starts. */
    reply_cost_micros?: number | null;
    /** ASST-C01: whether the chosen model's service can be called, and which services can. */
    calls_ready?: boolean;
    call_providers?: string[];
    /** ASST-C11: the voices of the chosen model. */
    call_voices?: CallVoice[];
    ai: {
        usage: AssistantUsage;
    };
};

const MAX_NAME_CHARS = 80;
const MAX_PERSONALITY_CHARS = 2000;

/**
 * ASST-B03: Dedicated Administration -> Executive Assistant page.
 * Controls the text chat and voice call switches (ASST-C01), a monthly limit for each,
 * assistant name & personality prompt, and avatar style.
 */
export default function Assistant({
    settings,
    about_me,
    my_name = '',
    reply_cost_micros,
    calls_ready = false,
    call_providers = [],
    call_voices = [],
    ai,
}: Props) {
    const t = useTranslations('admin');
    const a = useTranslations('assistant');
    const c = useTranslations('common');
    const { save, pending, refusal } = useSaveSetting();

    const aiEnabled = settingOf(settings, 'ai.enabled').value === true;
    const chatEnabled = settingOf(settings, 'ai.assistant_chat_enabled').value === true;
    const callEnabled = settingOf(settings, 'ai.assistant_call_enabled').value === true;
    const localOnly = settingOf(settings, 'ai.local_only').value === true;
    const avatarRaw = settingOf(settings, 'ai.assistant_avatar').value;
    const selectedAvatar = ASSISTANT_FACES.find((face) => face === avatarRaw) ?? 'classic';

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
                        <CapabilityCard
                            feature="chat"
                            label={t('aiAssistantChatToggle')}
                            hint={t('aiAssistantChatHelp')}
                            checked={chatEnabled}
                            capLabel={t('aiAssistantChatCapLabel')}
                            initialCap={settingOf(settings, 'ai.assistant_chat_monthly_budget_micros').value}
                            usage={ai.usage.assistant_chat}
                            replyCost={reply_cost_micros ?? 0}
                            save={save}
                            disabled={pending}
                            saveLabel={c('save')}
                        />
                        <CapabilityCard
                            feature="call"
                            label={t('aiAssistantCallToggle')}
                            hint={t('aiAssistantCallHelp')}
                            notice={
                                localOnly ? (
                                    t('aiAssistantCallLocalOnly')
                                ) : !calls_ready ? (
                                    <>
                                        {t(
                                            call_providers.length > 0
                                                ? 'aiAssistantCallNeedsModel'
                                                : 'aiAssistantCallNeedsVoice',
                                        )}{' '}
                                        <Link href="/admin/ai" className="font-medium text-accent underline">
                                            {t('aiAssistantCallConnect')}
                                        </Link>
                                    </>
                                ) : callEnabled && !chatEnabled ? (
                                    t('aiAssistantCallNeedsChat')
                                ) : null
                            }
                            checked={callEnabled}
                            // One that is on can always be switched off.
                            locked={!calls_ready && !callEnabled}
                            capLabel={t('aiAssistantCallCapLabel')}
                            initialCap={settingOf(settings, 'ai.assistant_call_monthly_budget_micros').value}
                            usage={ai.usage.assistant_call}
                            save={save}
                            disabled={pending}
                            saveLabel={c('save')}
                        >
                            {call_providers.length > 0 && !localOnly && (
                                <CallModel
                                    // Another model has other voices.
                                    key={String(settingOf(settings, 'ai.assistant_call_model').value)}
                                    settings={settings}
                                    connected={call_providers}
                                    voices={call_voices}
                                    save={save}
                                    disabled={pending}
                                />
                            )}
                        </CapabilityCard>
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

                <RecordSection title={a('aboutMe')}>
                    <div className="grid gap-4 rounded-2xl border border-border/60 bg-surface/50 p-4">
                        <p className="text-sm text-text-muted">{a('aboutMeOwn')}</p>
                        <AboutMe saved={about_me ?? ''} name={my_name} />
                    </div>
                </RecordSection>

                <RecordSection title={t('assistantAvatarTitle')}>
                    <div className="grid gap-4 rounded-2xl border border-border/60 bg-surface/50 p-4">
                        <p className="text-sm text-text-muted">{t('assistantAvatarHelp')}</p>
                        <div
                            role="radiogroup"
                            aria-label={t('assistantAvatarTitle')}
                            className="grid grid-cols-2 gap-3 sm:grid-cols-4"
                        >
                            {ASSISTANT_FACES.map((variant) => {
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
                                        <AssistantAvatar variant={variant} size="lg" />
                                        <span className="text-sm font-semibold text-text">
                                            {t(`assistantAvatar_${variant}`)}
                                        </span>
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
    feature,
    label,
    hint,
    notice,
    checked,
    capLabel,
    initialCap,
    usage,
    replyCost = 0,
    save,
    disabled,
    saveLabel,
    locked = false,
    children,
}: {
    feature: 'chat' | 'call';
    label: string;
    hint: string;
    /** Why it does not work although it is on. */
    notice?: ReactNode;
    checked: boolean;
    capLabel: string;
    initialCap: unknown;
    usage: FeatureBudgetUsage;
    replyCost?: number;
    save: Save;
    disabled: boolean;
    saveLabel: string;
    /** It cannot be switched on as things are. */
    locked?: boolean;
    children?: ReactNode;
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
            save({ key: `ai.assistant_${feature}_monthly_budget_micros`, value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setCapError(t('aiBudgetInvalid'));
            return;
        }
        setCapError(undefined);
        save({ key: `ai.assistant_${feature}_monthly_budget_micros`, value: Math.round(parsed * 1_000_000) });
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
                    disabled={disabled || locked}
                    aria-label={label}
                    onCheckedChange={(value) => save({ key: `ai.assistant_${feature}_enabled`, value: Boolean(value) })}
                />
            </label>
            {notice && (
                <p role="status" className="text-xs leading-relaxed text-status-warn-ink">
                    {notice}
                </p>
            )}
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
                {capOpen && replyCost > 0 && (
                    <p className="mt-2 text-xs leading-relaxed text-text-muted">
                        {/* Rounded up to the cent: a limit of exactly this amount lets a reply through. */}
                        {t('aiAssistantReplyCost', { amount: formatMicros(Math.ceil(replyCost / 10_000) * 10_000) })}
                    </p>
                )}
            </div>
            {children}
        </div>
    );
}

Assistant.layout = adminLayout;
