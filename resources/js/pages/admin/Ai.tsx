import { Form, Head, router, usePage } from '@inertiajs/react';
import { AlertTriangle, ChevronDown, CircleCheck, Mic, PenLine, Plus, Search } from 'lucide-react';
import { useEffect, useId, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { useSaveSetting, type Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';
import { useWrite } from './write';

export type AiSlotId = 'text_primary' | 'text_fallback' | 'speech_primary' | 'speech_fallback' | 'embedding_primary';
export type AiModality = 'text' | 'speech' | 'embedding';
export type AiProviderId =
    | 'openrouter'
    | 'openai'
    | 'anthropic'
    | 'gemini'
    | 'elevenlabs'
    | 'ollama'
    | 'openai_compatible';

export type ModelCapabilities = {
    streaming: boolean;
    structured_output: boolean;
    tools: boolean;
    transcription: boolean;
    embeddings: boolean;
    mixed_ar_en: boolean;
    diarization: boolean;
};

export type ModelPricing =
    | { kind: 'local_free' }
    | { kind: 'text_tokens'; input_micros_per_million: number; output_micros_per_million: number }
    | { kind: 'audio_minutes'; micros_per_minute: number }
    | { kind: 'embedding_tokens'; input_micros_per_million: number };

export type QualifiedModel = {
    provider: AiProviderId;
    modality: AiModality;
    model: string;
    label: string;
    retires_on: string | null;
    estimated_price: boolean;
    recommended: boolean;
    capabilities: ModelCapabilities;
    pricing: ModelPricing;
};

export type ConnectionStatus = {
    provider: AiProviderId;
    credentials_unreadable: boolean;
    endpoint_blocked_reason: string | null;
    destination_label: string | null;
    base_url: string | null;
    is_local: boolean;
};

export type SlotStatus = {
    slot: AiSlotId;
    modality: AiModality;
    configured: boolean;
    credentials_unreadable: boolean;
    endpoint_blocked_reason: string | null;
    provider: AiProviderId | null;
    model: string | null;
    destination_label: string | null;
    is_local: boolean;
    capabilities: ModelCapabilities | null;
    pricing: ModelPricing | null;
    estimated_price: boolean;
    last_tested_at: string | null;
    last_test_ok: boolean | null;
    last_test_error: string | null;
    updated_at: string | null;
};

export type DestinationEntry = {
    configured: boolean;
    blocked_by_local_only: boolean;
    unusable_reason: string | null;
    provider: AiProviderId | null;
    model: string | null;
    destination_kind: 'local' | 'external' | null;
    destination_label: string | null;
};

export type CapabilityUsageRow = {
    capability: string;
    run_count: number;
    spent_micros: number;
    input_tokens: number;
    output_tokens: number;
    audio_seconds: number;
};

export type UncertainRunSummary = {
    id: string;
    capability: string;
    provider: string;
    model: string;
    uncertain_micros: number;
    created_at: string;
};

export type MonthlyUsageSummary = {
    month: string;
    limit_micros: number | null;
    warning_percent: number;
    spent_micros: number;
    reserved_micros: number;
    uncertain_micros: number;
    remaining_micros: number | null;
    approaching_limit: boolean;
    limit_reached: boolean;
    uncertain_run_count: number;
    uncertain_runs: UncertainRunSummary[];
    by_capability: CapabilityUsageRow[];
};

export type EligibleModuleCount = {
    module: 'tasks' | 'notes' | 'people' | 'committees' | 'committee_decisions' | 'kpis';
    count: number;
};

export type SemanticSearchOverview = {
    refinement_target: string | null;
    refinement_enabled: boolean;
    rerank_enabled: boolean;
    rerank_target: string | null;
    aliases_enabled: boolean;
    aliases_indexed: number;
    pgvector_enabled: boolean;
    enabled: boolean;
    paused: boolean;
    needs_reapproval: boolean;
    eligible_modules: EligibleModuleCount[];
    total_eligible_records: number;
    indexed_records: number;
    indexing_in_progress: boolean;
    estimated_backfill_micros: number | null;
    estimated_price: boolean;
};

export type AiOverview = {
    connections: ConnectionStatus[];
    slots: SlotStatus[];
    destinations: {
        local_only: boolean;
        failover_enabled: boolean;
        text: DestinationEntry;
        speech: DestinationEntry;
        embedding: DestinationEntry;
    };
    semantic_search: SemanticSearchOverview;
    usage: MonthlyUsageSummary;
    catalog: QualifiedModel[];
    allow_private: boolean;
    approved_local_endpoints: string[];
    members: { id: string; name: string }[];
};

type Props = { settings: Setting[]; ai: AiOverview };

const PROVIDERS_BY_MODALITY: Record<AiModality, AiProviderId[]> = {
    text: ['openrouter', 'openai', 'anthropic', 'gemini', 'ollama', 'openai_compatible'],
    speech: ['openai', 'gemini', 'elevenlabs', 'openai_compatible'],
    embedding: ['openai', 'gemini', 'openrouter', 'ollama', 'openai_compatible'],
};

const ALL_PROVIDERS: AiProviderId[] = [
    'anthropic',
    'openai',
    'gemini',
    'openrouter',
    'elevenlabs',
    'ollama',
    'openai_compatible',
];

const PROVIDER_LABELS: Record<AiProviderId, string> = {
    openrouter: 'OpenRouter',
    openai: 'OpenAI',
    anthropic: 'Anthropic',
    gemini: 'Google Gemini',
    elevenlabs: 'ElevenLabs',
    ollama: 'Ollama (Local)',
    openai_compatible: 'OpenAI-compatible',
};

const ACCESS_MODES = ['everyone', 'admins', 'selected'] as const;
const RETENTION_MODES = ['review_or_days', 'after_transcription', 'days', 'indefinite'] as const;

// Chooses "type a model ID" for a self-hosted server, whose list may not hold everything it serves.
const CUSTOM_MODEL = '__custom__';
const panelCard = 'entity-surface grid gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5';

function isSelfHosted(provider: AiProviderId) {
    return provider === 'ollama' || provider === 'openai_compatible';
}

export function formatMicros(micros: number): string {
    const dollars = micros / 1_000_000;
    if (dollars === 0) return '$0.00';
    if (dollars < 0.01) return `$${dollars.toFixed(4)}`;
    return `$${dollars.toFixed(2)}`;
}

// AI-B01..B04: Administration -> AI control plane. Always reachable by admins even while AI is off.
export default function Ai({ settings, ai }: Props) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('ai')} />
            <div className="grid max-w-3xl gap-3">
                {refusal}
                <AiControlPlane settings={settings} ai={ai} save={save} disabled={pending} />
            </div>
        </>
    );
}

Ai.layout = adminLayout;

export function AiControlPlane({ settings, ai, save, disabled }: Props & { save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const enabled = settingOf(settings, 'ai.enabled').value === true;
    const localOnly = settingOf(settings, 'ai.local_only').value === true;
    const failover = settingOf(settings, 'ai.failover_enabled').value === true;
    const [adding, setAdding] = useState(ai.connections.length === 0);

    return (
        <div className="grid gap-3">
            <div className={panel}>
                <SwitchRow
                    label={t('aiEnabled')}
                    hint={t('aiEnabledHelp')}
                    checked={enabled}
                    disabled={disabled}
                    onChange={(value) => save({ key: 'ai.enabled', value })}
                />
                <Access settings={settings} members={ai.members} save={save} disabled={disabled} />
            </div>

            <RecordSection title={t('aiProviders')}>
                <div className={panelCard}>
                    {ai.connections.length === 0 && <p className="text-sm text-text-muted">{t('aiNoProviders')}</p>}
                    {ai.connections.map((connection) => (
                        <ProviderRow key={connection.provider} connection={connection} />
                    ))}
                    {adding && ai.connections.length < ALL_PROVIDERS.length ? (
                        <ConnectForm
                            connected={ai.connections.map((each) => each.provider)}
                            done={() => setAdding(false)}
                            cancel={ai.connections.length > 0 ? () => setAdding(false) : undefined}
                        />
                    ) : (
                        ai.connections.length < ALL_PROVIDERS.length && (
                            <TextAction onClick={() => setAdding(true)}>
                                <Plus className="size-4" aria-hidden={true} />
                                {t('aiAddProvider')}
                            </TextAction>
                        )
                    )}
                </div>
            </RecordSection>

            {ai.connections.length > 0 && (
                <RecordSection title={t('aiModels')}>
                    <div className="grid gap-4">
                        {(['text', 'speech', 'embedding'] as const).map((modality) => (
                            <Job
                                key={modality}
                                modality={modality}
                                ai={ai}
                                localOnly={localOnly}
                                failover={failover}
                                addProvider={() => setAdding(true)}
                            />
                        ))}
                    </div>
                </RecordSection>
            )}

            <SemanticSearch settings={settings} ai={ai} save={save} disabled={disabled} />

            <Spending settings={settings} usage={ai.usage} save={save} disabled={disabled} />

            <Disclosure label={t('aiAdvanced')} note={localOnly ? t('aiLocalOnlyOn') : undefined}>
                <div className={panel}>
                    <SwitchRow
                        label={t('aiLocalOnly')}
                        hint={t('aiLocalOnlyHelp')}
                        checked={localOnly}
                        disabled={disabled}
                        onChange={(value) => save({ key: 'ai.local_only', value })}
                    />
                </div>
                <Advanced settings={settings} save={save} disabled={disabled} />
            </Disclosure>
        </div>
    );
}

// AI-B14: who may use AI while it is on.
function Access({
    settings,
    members,
    save,
    disabled,
}: {
    settings: Setting[];
    members: AiOverview['members'];
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const raw = settingOf(settings, 'ai.access').value;
    const mode = ACCESS_MODES.find((each) => each === raw) ?? 'everyone';
    const stored = settingOf(settings, 'ai.access_members').value;
    const chosen = members.filter((member) => Array.isArray(stored) && stored.includes(member.id)).map((m) => m.id);

    return (
        <div className="grid gap-3 px-4 py-4">
            <Field label={t('aiAccess')}>
                {(control) => (
                    <Select
                        value={mode}
                        disabled={disabled}
                        onValueChange={(value) => value && save({ key: 'ai.access', value })}
                    >
                        <SelectTrigger id={control.id}>
                            <SelectValue>{t(`aiAccess_${mode}`)}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            {ACCESS_MODES.map((each) => (
                                <SelectItem key={each} value={each}>
                                    {t(`aiAccess_${each}`)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                )}
            </Field>
            <p className="text-xs text-text-muted">{t('aiAccessHint')}</p>
            {mode === 'selected' && (
                <div role="group" aria-label={t('aiAccess_selected')} className="grid max-h-64 overflow-y-auto">
                    {members.length === 0 && <p className="text-sm text-text-muted">{t('aiAccessNoMembers')}</p>}
                    {members.map((member) => (
                        <label key={member.id} className="flex min-h-11 cursor-pointer items-center gap-3 text-sm">
                            <Checkbox
                                checked={chosen.includes(member.id)}
                                disabled={disabled}
                                onCheckedChange={(checked) =>
                                    save({
                                        key: 'ai.access_members',
                                        value: checked
                                            ? [...chosen, member.id]
                                            : chosen.filter((id) => id !== member.id),
                                    })
                                }
                            />
                            <span className="text-text">{member.name}</span>
                        </label>
                    ))}
                </div>
            )}
        </div>
    );
}

function useAiErrorLabel() {
    const t = useTranslations('admin');

    return (code: string | undefined, fallback: string) => {
        if (!code) return undefined;
        try {
            return t(`aiError_${code}` as never);
        } catch {
            return fallback;
        }
    };
}

function TextAction({ onClick, children }: { onClick: () => void; children: ReactNode }) {
    return (
        <Button type="button" variant="ghost" size="sm" className="justify-self-start px-2" onClick={onClick}>
            {children}
        </Button>
    );
}

function Disclosure({ label, note, children }: { label: string; note?: string; children: ReactNode }) {
    const [open, setOpen] = useState(false);

    return (
        <section className="grid gap-3">
            <button
                type="button"
                aria-expanded={open}
                onClick={() => setOpen(!open)}
                className="flex min-h-11 items-center gap-2 rounded-lg px-1 text-start text-sm font-medium text-text outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <ChevronDown
                    className={cn('size-4 shrink-0 transition-transform', !open && '-rotate-90 rtl:rotate-90')}
                    aria-hidden={true}
                />
                {label}
                {note && <span className="text-xs font-normal text-warning">{note}</span>}
            </button>
            {open && children}
        </section>
    );
}

// AI-B02: a connected provider. Its key is never shown, only replaced or forgotten.
function ProviderRow({ connection }: { connection: ConnectionStatus }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const remove = useWrite();
    const [mode, setMode] = useState<'idle' | 'replace' | 'remove'>('idle');
    const name = PROVIDER_LABELS[connection.provider];
    const problem = connection.credentials_unreadable ? 'credentials' : connection.endpoint_blocked_reason;

    return (
        <div className="grid gap-3 border-b border-border/50 pb-3 last:border-0 last:pb-0">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="grid gap-0.5">
                    <span className="text-nav font-medium text-text">{name}</span>
                    {problem ? (
                        <span className="text-xs text-danger">{errorFor(problem, t('aiDestinationUnusable'))}</span>
                    ) : (
                        <span className="flex items-center gap-1.5 text-xs text-success">
                            <CircleCheck className="size-3.5 shrink-0" aria-hidden={true} />
                            {t('aiConnected')}
                        </span>
                    )}
                </div>
                <div className="flex items-center gap-1">
                    <Button type="button" variant="ghost" size="sm" onClick={() => setMode('replace')}>
                        {t('aiReplaceKey')}
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="text-danger"
                        aria-label={t('aiRemoveNamed', { name })}
                        onClick={() => setMode('remove')}
                    >
                        {t('aiRemoveProvider')}
                    </Button>
                </div>
            </div>
            {mode === 'replace' && (
                <ConnectForm connection={connection} done={() => setMode('idle')} cancel={() => setMode('idle')} />
            )}
            {mode === 'remove' && (
                <div className="flex flex-wrap items-center gap-2 text-sm">
                    <span className="text-text">{t('aiRemoveConfirm', { name })}</span>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="text-danger"
                        disabled={remove.pending}
                        onClick={() =>
                            remove.send({ url: `/admin/ai/providers/${connection.provider}`, method: 'delete' })
                        }
                    >
                        {t('aiRemoveProvider')}
                    </Button>
                    <Button type="button" variant="ghost" size="sm" onClick={() => setMode('idle')}>
                        {c('cancel')}
                    </Button>
                </div>
            )}
        </div>
    );
}

// AI-B02: one step to connect. The server asks the provider before saving anything.
function ConnectForm({
    connection,
    connected = [],
    done,
    cancel,
}: {
    connection?: ConnectionStatus;
    connected?: AiProviderId[];
    done: () => void;
    cancel?: () => void;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const choices = ALL_PROVIDERS.filter((each) => !connected.includes(each));
    const [chosen, setChosen] = useState<AiProviderId>(connection?.provider ?? choices[0] ?? 'anthropic');
    const [customAddress, setCustomAddress] = useState(Boolean(connection?.base_url));
    const selfHosted = isSelfHosted(chosen);

    return (
        <Form
            key={chosen}
            action={`/admin/ai/providers/${chosen}`}
            method="put"
            className="grid gap-3"
            options={{ preserveScroll: true }}
            onSuccess={done}
        >
            {({ errors: failed, processing }) => (
                <>
                    <div className="grid items-start gap-3 sm:grid-cols-2">
                        {!connection && (
                            <Field label={t('aiProvider')}>
                                {(control) => (
                                    <Select value={chosen} onValueChange={(next) => next && setChosen(next)}>
                                        <SelectTrigger id={control.id}>
                                            <SelectValue>{PROVIDER_LABELS[chosen]}</SelectValue>
                                        </SelectTrigger>
                                        <SelectContent>
                                            {choices.map((each) => (
                                                <SelectItem key={each} value={each}>
                                                    {PROVIDER_LABELS[each]}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                            </Field>
                        )}
                        <Field
                            label={selfHosted ? t('aiApiKeyOptional') : t('aiApiKey')}
                            error={errorFor(failed.api_key, t('aiTestFailed'))}
                        >
                            {(control) => (
                                <Input
                                    name="api_key"
                                    dir="ltr"
                                    type="password"
                                    autoComplete="new-password"
                                    {...control}
                                />
                            )}
                        </Field>
                        {(selfHosted || customAddress) && (
                            <Field
                                label={selfHosted ? t('aiEndpointUrlRequired') : t('aiEndpointUrlOptional')}
                                error={errorFor(failed.base_url, t('aiError_invalid_url'))}
                            >
                                {(control) => (
                                    <Input
                                        name="base_url"
                                        dir="ltr"
                                        required={selfHosted}
                                        defaultValue={connection?.base_url ?? ''}
                                        placeholder={selfHosted ? 'http://127.0.0.1:11434/v1' : undefined}
                                        {...control}
                                    />
                                )}
                            </Field>
                        )}
                    </div>
                    {!selfHosted && !customAddress && (
                        <TextAction onClick={() => setCustomAddress(true)}>{t('aiCustomAddress')}</TextAction>
                    )}
                    <div className="flex items-center gap-2">
                        <Button type="submit" size="sm" disabled={processing}>
                            {processing ? t('aiConnecting') : t('aiConnect')}
                        </Button>
                        {cancel && (
                            <Button type="button" variant="ghost" size="sm" onClick={cancel}>
                                {c('cancel')}
                            </Button>
                        )}
                    </div>
                </>
            )}
        </Form>
    );
}

// AI-B02, AI-B03: what a model is for, which one does it, and an optional backup.
function Job({
    modality,
    ai,
    localOnly,
    failover,
    addProvider,
}: {
    modality: AiModality;
    ai: AiOverview;
    localOnly: boolean;
    failover: boolean;
    addProvider: () => void;
}) {
    const t = useTranslations('admin');
    const [addingBackup, setAddingBackup] = useState(false);
    const slotOf = (id: AiSlotId) => ai.slots.find((slot) => slot.slot === id);
    const primary = slotOf(`${modality}_primary`);
    const backup = modality === 'embedding' ? undefined : slotOf(`${modality}_fallback`);
    const providers = ai.connections
        .map((each) => each.provider)
        .filter((provider) => PROVIDERS_BY_MODALITY[modality].includes(provider));
    const showBackup = addingBackup || Boolean(backup?.configured && failover);
    const Icon = modality === 'text' ? PenLine : modality === 'speech' ? Mic : Search;

    return (
        <section aria-label={t(`aiJob_${modality}`)} className={panelCard}>
            <header className="flex items-center gap-3">
                <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent">
                    <Icon className="size-5" aria-hidden={true} />
                </span>
                <div className="grid">
                    <h4 className="text-base font-semibold text-text">{t(`aiJob_${modality}`)}</h4>
                    <p className="text-xs text-text-muted">{t(`aiJobHint_${modality}`)}</p>
                </div>
            </header>
            {providers.length === 0 ? (
                <div className="grid gap-1">
                    <p className="text-sm text-text-muted">{t(`aiJobNeeds_${modality}`)}</p>
                    <TextAction onClick={addProvider}>
                        <Plus className="size-4" aria-hidden={true} />
                        {t('aiAddProvider')}
                    </TextAction>
                </div>
            ) : (
                <>
                    {primary && (
                        <ModelChoice
                            key={`${primary.updated_at}-${primary.last_tested_at}`}
                            label={t(`aiSlot_${primary.slot}`)}
                            slot={primary}
                            providers={providers}
                            catalog={ai.catalog}
                            localOnly={localOnly}
                        />
                    )}
                    {backup && showBackup && (
                        <ModelChoice
                            key={`${backup.updated_at}-${backup.last_tested_at}`}
                            label={t(`aiSlot_${backup.slot}`)}
                            hint={t('aiBackupHint')}
                            slot={backup}
                            providers={providers}
                            catalog={ai.catalog}
                            localOnly={localOnly}
                            onRemoved={() => setAddingBackup(false)}
                        />
                    )}
                    {primary?.configured && backup && !showBackup && (
                        <Button
                            type="button"
                            variant="outline"
                            className="w-full border-dashed"
                            onClick={() => setAddingBackup(true)}
                        >
                            <Plus className="size-4" aria-hidden={true} />
                            {t('aiAddBackup')}
                        </Button>
                    )}
                </>
            )}
        </section>
    );
}

// The provider narrows the list; the model is saved as soon as it is chosen.
function ModelChoice({
    label,
    hint,
    slot,
    providers,
    catalog,
    localOnly,
    onRemoved,
}: {
    label: string;
    hint?: string;
    slot: SlotStatus;
    providers: AiProviderId[];
    catalog: QualifiedModel[];
    localOnly: boolean;
    onRemoved?: () => void;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const write = useWrite();
    const test = useWrite();
    const [provider, setProvider] = useState<AiProviderId | undefined>(
        () => providers.find((each) => each === slot.provider) ?? (providers.length === 1 ? providers[0] : undefined),
    );
    const [typing, setTyping] = useState(false);
    const [typed, setTyped] = useState('');
    const offered = catalog.filter((item) => item.modality === slot.modality);
    const current = offered.find((item) => item.provider === slot.provider && item.model === slot.model);
    const saved = provider === slot.provider;
    const listed = offered.filter((item) => item.provider === provider);
    const recommended = listed.filter((item) => item.recommended);
    const rest = listed.filter((item) => !item.recommended);
    const item = (each: QualifiedModel) => (
        <SelectItem key={each.model} value={each.model}>
            <bdi dir="ltr" className="truncate">
                {each.label}
            </bdi>
        </SelectItem>
    );
    const url = `/admin/ai/models/${slot.slot}`;
    const choose = (model: string) => write.send({ url, method: 'put', data: { provider, model } });
    const refused = write.errors.provider ?? write.errors.model;
    const blocked = slot.configured && localOnly && !slot.is_local;
    const problem = slot.credentials_unreadable ? 'credentials' : slot.endpoint_blocked_reason;
    const flash = usePage().flash as { ai_test_ok?: { slot?: string } } | undefined;
    const failed =
        test.errors.ai_test ?? (slot.last_test_ok === false ? (slot.last_test_error ?? undefined) : undefined);
    const passed = saved && !failed && (flash?.ai_test_ok?.slot === slot.slot || slot.last_test_ok === true);

    return (
        <div
            role="group"
            aria-label={label}
            className="grid gap-3 rounded-xl border border-border bg-surface-raised/40 p-4"
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="grid">
                    <h5 className="text-sm font-semibold text-text">{label}</h5>
                    {hint && <p className="text-xs text-text-muted">{hint}</p>}
                </div>
                {passed && (
                    <span
                        role="status"
                        className="flex items-center gap-1.5 rounded-full bg-success/10 px-2.5 py-1 text-xs text-success"
                    >
                        <CircleCheck className="size-3.5 shrink-0" aria-hidden={true} />
                        {t('aiLastTestOk')}
                    </span>
                )}
            </div>
            <div className="grid items-start gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
                <Field label={t('aiProvider')}>
                    {(control) => (
                        <Select
                            value={provider ?? null}
                            disabled={write.pending}
                            onValueChange={(next) => {
                                if (!next) return;
                                setProvider(next);
                                setTyping(false);
                            }}
                        >
                            <SelectTrigger id={control.id}>
                                <SelectValue>
                                    {provider ? PROVIDER_LABELS[provider] : t('aiChooseProvider')}
                                </SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                                {providers.map((each) => (
                                    <SelectItem key={each} value={each}>
                                        {PROVIDER_LABELS[each]}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}
                </Field>
                <Field label={t('aiModelId')}>
                    {(control) => (
                        <Select
                            value={saved ? slot.model : null}
                            disabled={!provider || write.pending}
                            onValueChange={(next) => {
                                if (!next) return;
                                if (next === CUSTOM_MODEL) setTyping(true);
                                else choose(next);
                            }}
                        >
                            <SelectTrigger id={control.id}>
                                <SelectValue>
                                    {saved && slot.model ? (
                                        <bdi dir="ltr">{current?.label ?? slot.model}</bdi>
                                    ) : (
                                        t('aiChooseModel')
                                    )}
                                </SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                                {recommended.length > 0 && (
                                    <SelectGroup label={t('aiModelRecommended')}>{recommended.map(item)}</SelectGroup>
                                )}
                                {recommended.length > 0 && rest.length > 0 ? (
                                    <SelectGroup label={t('aiModelAll')}>{rest.map(item)}</SelectGroup>
                                ) : (
                                    rest.map(item)
                                )}
                                {provider && isSelfHosted(provider) && (
                                    <SelectItem value={CUSTOM_MODEL}>{t('aiModelCustomOption')}</SelectItem>
                                )}
                            </SelectContent>
                        </Select>
                    )}
                </Field>
            </div>

            {typing && (
                <div className="flex items-center gap-2">
                    <Input
                        dir="ltr"
                        aria-label={t('aiModelCustomOption')}
                        value={typed}
                        onChange={(event) => setTyped(event.target.value)}
                    />
                    <Button type="button" size="sm" disabled={!typed.trim()} onClick={() => choose(typed.trim())}>
                        {c('save')}
                    </Button>
                </div>
            )}

            {refused && (
                <p role="alert" className="text-xs text-danger">
                    {errorFor(refused, t('aiDestinationUnusable'))}
                </p>
            )}

            {slot.configured && !saved && (
                <p className="text-xs text-text-muted">
                    {t('aiStillUsing', { model: current?.label ?? slot.model ?? '' })}
                </p>
            )}

            {slot.configured && saved && (
                <div className="grid gap-1 text-xs empty:hidden">
                    {failed && (
                        <p role="alert" className="text-danger">
                            {errorFor(failed, t('aiTestFailed'))}
                        </p>
                    )}
                    {problem && <p className="text-danger">{errorFor(problem, t('aiDestinationUnusable'))}</p>}
                    {blocked && (
                        <p className="flex items-center gap-1.5 text-warning">
                            <AlertTriangle className="size-3.5 shrink-0" aria-hidden={true} />
                            {t('aiBlockedByLocalOnly')}
                        </p>
                    )}
                    {!current && !isSelfHosted(slot.provider ?? 'ollama') && (
                        <p className="text-warning">{t('aiModelUnlisted')}</p>
                    )}
                    {current?.retires_on && (
                        <p className="text-warning">{t('aiModelRetires', { date: current.retires_on })}</p>
                    )}
                </div>
            )}

            {(onRemoved || (slot.configured && saved)) && (
                <div className="flex flex-wrap items-center gap-2 border-t border-border/60 pt-3">
                    {slot.configured && saved && slot.destination_label && (
                        <p className="flex min-w-0 flex-wrap items-center gap-x-2 text-xs text-text-muted">
                            <span>{slot.is_local ? t('aiDestinationLocal') : t('aiDestinationExternal')}</span>
                            <bdi dir="ltr">{slot.destination_label}</bdi>
                            {slot.estimated_price && <span>· {t('aiPricingEstimated')}</span>}
                        </p>
                    )}
                    <div className="ms-auto flex items-center gap-1">
                        {slot.configured && saved && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={test.pending}
                                onClick={() => test.send({ url: `${url}/test`, method: 'post' })}
                            >
                                {test.pending ? t('aiTesting') : t('aiTestConnection')}
                            </Button>
                        )}
                        {onRemoved && (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="text-danger"
                                aria-label={t('aiRemoveNamed', { name: label })}
                                onClick={() => {
                                    if (slot.configured) write.send({ url, method: 'delete', done: onRemoved });
                                    else onRemoved();
                                }}
                            >
                                {t('aiRemoveProvider')}
                            </Button>
                        )}
                    </div>
                </div>
            )}
        </div>
    );
}

// AI-B15: explicit admin consent, egress summary, backfill cap, and pause/resume/clear controls.
function SemanticSearch({ settings, ai, save, disabled }: Props & { save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const control = useWrite();
    const clear = useWrite();
    const [confirmClear, setConfirmClear] = useState(false);

    const semantic = ai.semantic_search;
    const dest = ai.destinations.embedding;
    const textDestination = ai.destinations.text;
    const flash = usePage().flash as { semantic_index_cleared?: boolean } | undefined;

    const capMicros = settingOf(settings, 'ai.semantic_backfill_budget_micros').value;
    const initialCap = typeof capMicros === 'number' ? String(Number((capMicros / 1_000_000).toFixed(2))) : '';
    const [capDollars, setCapDollars] = useState(initialCap);
    const [capError, setCapError] = useState<string | undefined>();

    const aiEnabled = settingOf(settings, 'ai.enabled').value === true;
    const blockedByLocalOnly = semantic.enabled && dest.blocked_by_local_only;
    const waitingForAi = semantic.enabled && !aiEnabled;

    const canApprove =
        semantic.pgvector_enabled && dest.configured && !dest.blocked_by_local_only && !dest.unusable_reason;
    const missingEmbeddings =
        semantic.enabled &&
        !semantic.indexing_in_progress &&
        semantic.indexed_records < semantic.total_eligible_records &&
        !semantic.paused &&
        !semantic.needs_reapproval &&
        !waitingForAi &&
        !blockedByLocalOnly;
    const statusKey = !semantic.enabled
        ? 'aiSemanticStatus_off'
        : blockedByLocalOnly
          ? 'aiSemanticStatus_blocked'
          : semantic.needs_reapproval
            ? 'aiSemanticStatus_reapproval'
            : waitingForAi
              ? 'aiSemanticStatus_waitingAi'
              : semantic.paused
                ? 'aiSemanticStatus_paused'
                : semantic.indexing_in_progress
                  ? 'aiSemanticStatus_indexing'
                  : missingEmbeddings
                    ? 'aiSemanticStatus_waiting'
                    : 'aiSemanticStatus_active';
    const statusTone = !semantic.enabled
        ? 'bg-text/[0.06] text-text-muted'
        : blockedByLocalOnly || semantic.needs_reapproval || missingEmbeddings
          ? 'bg-warning/15 text-warning'
          : waitingForAi || semantic.paused
            ? 'bg-warning/10 text-warning'
            : semantic.indexing_in_progress
              ? 'bg-accent/15 text-accent'
              : 'bg-success/10 text-success';

    const totalEligible = semantic.total_eligible_records;
    const indexedCount = Math.min(semantic.indexed_records, totalEligible);
    const progressPercent =
        totalEligible === 0
            ? semantic.enabled && !semantic.indexing_in_progress
                ? 100
                : 0
            : Math.min(100, Math.round((indexedCount / totalEligible) * 100));
    const isComplete =
        semantic.enabled &&
        !blockedByLocalOnly &&
        !waitingForAi &&
        !semantic.paused &&
        !semantic.needs_reapproval &&
        !semantic.indexing_in_progress &&
        indexedCount >= totalEligible;
    const showProgressBar =
        !isComplete &&
        (semantic.enabled || semantic.indexed_records > 0) &&
        (semantic.indexing_in_progress || (totalEligible > 0 && indexedCount < totalEligible));
    const progressFillTone =
        blockedByLocalOnly || semantic.needs_reapproval || semantic.paused || waitingForAi ? 'bg-warning' : 'bg-accent';

    const updatingAliases =
        semantic.aliases_enabled &&
        semantic.aliases_indexed < totalEligible &&
        !semantic.paused &&
        !waitingForAi &&
        !semantic.needs_reapproval &&
        !blockedByLocalOnly;
    useEffect(() => {
        if (!semantic.indexing_in_progress && !updatingAliases && !missingEmbeddings) return;
        let polls = 0;
        const timer = window.setInterval(() => {
            router.reload({ only: ['ai'] });
            if (!semantic.indexing_in_progress && ++polls >= 20) window.clearInterval(timer);
        }, 3000);
        return () => window.clearInterval(timer);
    }, [semantic.indexing_in_progress, updatingAliases, semantic.aliases_indexed, missingEmbeddings, indexedCount]);

    const saveCap = () => {
        const trimmed = capDollars.trim();
        if (trimmed === '') {
            setCapError(undefined);
            save({ key: 'ai.semantic_backfill_budget_micros', value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setCapError(t('aiBudgetInvalid'));
            return;
        }
        setCapError(undefined);
        save({ key: 'ai.semantic_backfill_budget_micros', value: Math.round(parsed * 1_000_000) });
    };

    const sendAction = (action: 'enable' | 'disable' | 'pause' | 'resume') =>
        control.send({ url: '/admin/ai/semantic-search', method: 'put', data: { action } });

    return (
        <RecordSection title={t('aiSemanticTitle')}>
            <div className={panel}>
                <SwitchRow
                    label={t('aiSemanticEnabled')}
                    hint={t('aiSemanticDescription')}
                    checked={semantic.enabled}
                    disabled={control.pending || (!semantic.enabled && !canApprove)}
                    onChange={(next) => sendAction(next ? 'enable' : 'disable')}
                />

                {semantic.enabled && (
                    <SwitchRow
                        label={t('aiSearchAliases')}
                        hint={
                            semantic.refinement_target
                                ? t('aiSearchAliasesHint', {
                                      model: textDestination.model ?? '',
                                      destination: textDestination.destination_label ?? '',
                                      indexed: semantic.aliases_indexed,
                                      total: totalEligible,
                                  })
                                : t('aiSearchRefinementNeedModel')
                        }
                        checked={semantic.aliases_enabled}
                        disabled={
                            control.pending ||
                            (!semantic.aliases_enabled &&
                                (!aiEnabled ||
                                    !semantic.refinement_target ||
                                    semantic.needs_reapproval ||
                                    blockedByLocalOnly))
                        }
                        onChange={(next) =>
                            control.send({
                                url: '/admin/ai/semantic-search',
                                method: 'put',
                                data: next
                                    ? { action: 'aliases', target: semantic.refinement_target }
                                    : { action: 'stop_aliases' },
                            })
                        }
                    />
                )}

                {semantic.enabled && (
                    <SwitchRow
                        label={t('aiSearchRerank')}
                        hint={semantic.rerank_target ? t('aiSearchRerankHint') : t('aiSearchRerankUnavailable')}
                        checked={semantic.rerank_enabled}
                        disabled={
                            control.pending ||
                            (!semantic.rerank_enabled && (!aiEnabled || !semantic.rerank_target || blockedByLocalOnly))
                        }
                        onChange={(next) =>
                            control.send({
                                url: '/admin/ai/semantic-search',
                                method: 'put',
                                data: next
                                    ? { action: 'rerank', target: semantic.rerank_target }
                                    : { action: 'stop_rerank' },
                            })
                        }
                    />
                )}

                {semantic.enabled && (
                    <SwitchRow
                        label={t('aiSearchRefinement')}
                        hint={
                            semantic.refinement_target
                                ? t(
                                      semantic.rerank_enabled
                                          ? 'aiSearchRefinementReranked'
                                          : semantic.aliases_enabled
                                            ? 'aiSearchRefinementIndexed'
                                            : 'aiSearchRefinementHint',
                                      {
                                          model: textDestination.model ?? '',
                                          destination: textDestination.destination_label ?? '',
                                      },
                                  )
                                : t('aiSearchRefinementNeedModel')
                        }
                        checked={semantic.refinement_enabled}
                        disabled={
                            control.pending ||
                            (!semantic.refinement_enabled &&
                                (!aiEnabled ||
                                    !semantic.refinement_target ||
                                    semantic.needs_reapproval ||
                                    blockedByLocalOnly))
                        }
                        onChange={(next) =>
                            control.send({
                                url: '/admin/ai/semantic-search',
                                method: 'put',
                                data: next
                                    ? { action: 'refine', target: semantic.refinement_target }
                                    : { action: 'stop_refining' },
                            })
                        }
                    />
                )}

                <div className="grid gap-4 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs font-medium text-text-muted">{t('aiSemanticStatusLabel')}</span>
                        <span
                            className={cn(
                                'inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium',
                                statusTone,
                            )}
                        >
                            {isComplete && <CircleCheck className="size-3.5 shrink-0" aria-hidden={true} />}
                            {isComplete ? (
                                <>
                                    <span>{t('aiSemanticProgressDone')}</span>
                                    {totalEligible > 0 && (
                                        <span className="tabular-nums">
                                            · {indexedCount}/{totalEligible}
                                        </span>
                                    )}
                                </>
                            ) : (
                                t(statusKey)
                            )}
                        </span>
                    </div>

                    {showProgressBar && (
                        <div className="grid gap-1.5">
                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                <span className="font-medium text-text">{t('aiSemanticProgressLabel')}</span>
                                <span className="tabular-nums text-text-muted">
                                    {t('aiSemanticProgressCount', {
                                        indexed: indexedCount,
                                        total: totalEligible,
                                        percent: progressPercent,
                                    })}
                                    {semantic.indexing_in_progress ? ` · ${t('aiSemanticProgressRunning')}` : ''}
                                </span>
                            </div>
                            <div
                                role="progressbar"
                                aria-label={t('aiSemanticProgressLabel')}
                                aria-valuemin={0}
                                aria-valuemax={100}
                                aria-valuenow={progressPercent}
                                className="h-2 w-full overflow-hidden rounded-full bg-text/[0.08]"
                            >
                                <div
                                    className={cn(
                                        'h-full rounded-full transition-[width] duration-300',
                                        progressFillTone,
                                    )}
                                    style={{ width: `${progressPercent}%` }}
                                />
                            </div>
                        </div>
                    )}

                    {!semantic.pgvector_enabled && (
                        <p
                            role="status"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <span>{t('aiSemanticPgvectorMissing')}</span>
                        </p>
                    )}

                    {blockedByLocalOnly && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <span>{t('aiBlockedByLocalOnly')}</span>
                        </p>
                    )}

                    {waitingForAi && !blockedByLocalOnly && (
                        <p
                            role="status"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <span>{t('aiSemanticWaitingForAi')}</span>
                        </p>
                    )}

                    {semantic.needs_reapproval && (
                        <div
                            role="alert"
                            className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <p className="flex min-w-0 flex-1 items-start gap-2">
                                <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                                <span>{t('aiSemanticReapprovalRequired')}</span>
                            </p>
                            <Button
                                type="button"
                                size="sm"
                                disabled={!canApprove || control.pending}
                                onClick={() => sendAction('enable')}
                            >
                                {t('aiSemanticRenewApproval')}
                            </Button>
                        </div>
                    )}

                    <div className="grid gap-3 rounded-xl border border-border/60 bg-surface-raised/30 p-4 text-xs">
                        <div className="grid gap-1">
                            <span className="font-medium text-text">{t('aiSemanticDestination')}</span>
                            {dest.configured && dest.destination_label ? (
                                <p className="text-text-muted">
                                    <span>
                                        {dest.destination_kind === 'local'
                                            ? t('aiDestinationLocal')
                                            : t('aiDestinationExternal')}
                                    </span>{' '}
                                    · <bdi dir="ltr">{dest.destination_label}</bdi>
                                    {dest.model && (
                                        <>
                                            {' '}
                                            · <bdi dir="ltr">{dest.model}</bdi>
                                        </>
                                    )}
                                </p>
                            ) : (
                                <p className="text-text-muted">{t('aiSemanticNeedModel')}</p>
                            )}
                            <p className="text-text-muted">{t('aiSemanticDestinationNote')}</p>
                        </div>

                        <div className="grid gap-1.5 border-t border-border/50 pt-3">
                            <span className="font-medium text-text">
                                {t('aiSemanticEligibleRecords', { count: semantic.total_eligible_records })}
                            </span>
                            <ul className="flex flex-wrap gap-x-4 gap-y-1 text-text-muted">
                                {semantic.eligible_modules.map((entry) => (
                                    <li key={entry.module}>
                                        {t(`aiSemanticModule_${entry.module}` as never)}: {entry.count}
                                    </li>
                                ))}
                            </ul>
                            <p className="text-text-muted">{t('aiSemanticExcludedNote')}</p>
                        </div>

                        {semantic.estimated_backfill_micros !== null && (
                            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/50 pt-3">
                                <span className="font-medium text-text">{t('aiSemanticEstimatedCost')}</span>
                                <span className="font-mono text-text">
                                    {semantic.estimated_backfill_micros === 0 && dest.destination_kind === 'local'
                                        ? t('aiSemanticFreeLocal')
                                        : formatMicros(semantic.estimated_backfill_micros)}
                                    {semantic.estimated_price && ` · ${t('aiPricingEstimated')}`}
                                </span>
                            </div>
                        )}
                    </div>

                    <div className="grid gap-1.5">
                        <div className="flex items-end gap-2">
                            <div className="min-w-0 flex-1">
                                <Field label={t('aiSemanticBackfillCapUsd')} error={capError}>
                                    {(controlProps) => (
                                        <Input
                                            dir="ltr"
                                            type="number"
                                            min="0"
                                            max="10000"
                                            step="1"
                                            value={capDollars}
                                            onChange={(event) => {
                                                setCapDollars(event.target.value);
                                                setCapError(undefined);
                                            }}
                                            placeholder={t('aiBudgetUnlimited')}
                                            {...controlProps}
                                        />
                                    )}
                                </Field>
                            </div>
                            <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveCap}>
                                {c('save')}
                            </Button>
                        </div>
                        <p className="text-xs text-text-muted">{t('aiSemanticBackfillCapHint')}</p>
                    </div>

                    {control.errors.semantic_search && (
                        <p role="alert" className="text-xs text-danger">
                            {errorFor(control.errors.semantic_search, t('aiDestinationUnusable'))}
                        </p>
                    )}

                    {flash?.semantic_index_cleared && (
                        <p role="status" className="text-xs text-success">
                            {t('aiSemanticIndexCleared')}
                        </p>
                    )}

                    <div className="flex flex-wrap items-center gap-2 border-t border-border/60 pt-3">
                        {semantic.enabled && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={control.pending}
                                onClick={() => sendAction(semantic.paused ? 'resume' : 'pause')}
                            >
                                {semantic.paused ? t('aiSemanticResume') : t('aiSemanticPause')}
                            </Button>
                        )}
                        {missingEmbeddings && canApprove && (
                            <Button
                                type="button"
                                size="sm"
                                disabled={control.pending}
                                onClick={() => sendAction('resume')}
                            >
                                {t('aiSemanticRebuild')}
                            </Button>
                        )}
                        <div className="ms-auto flex items-center gap-2">
                            {confirmClear ? (
                                <>
                                    <span className="text-xs text-text-muted">{t('aiSemanticClearConfirm')}</span>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="text-danger"
                                        disabled={clear.pending}
                                        onClick={() =>
                                            clear.send({
                                                url: '/admin/ai/semantic-search/index',
                                                method: 'delete',
                                                done: () => setConfirmClear(false),
                                            })
                                        }
                                    >
                                        {t('aiSemanticClearIndex')}
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => setConfirmClear(false)}
                                    >
                                        {c('cancel')}
                                    </Button>
                                </>
                            ) : (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    className="text-danger"
                                    disabled={clear.pending}
                                    onClick={() => setConfirmClear(true)}
                                >
                                    {t('aiSemanticClearIndex')}
                                </Button>
                            )}
                        </div>
                    </div>
                </div>
            </div>
        </RecordSection>
    );
}

// AI-B04: what was spent against the limit; the limit itself is behind a fold.
function Spending({
    settings,
    usage,
    save,
    disabled,
}: {
    settings: Setting[];
    usage: MonthlyUsageSummary;
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const reconcile = useWrite();
    const capability = (code: string) => {
        try {
            return t(`aiCapability_${code}` as never);
        } catch {
            return code;
        }
    };
    const currentMicros = settingOf(settings, 'ai.monthly_budget_micros').value;
    const initialDollars =
        typeof currentMicros === 'number' ? String(Number((currentMicros / 1_000_000).toFixed(2))) : '';
    const [budgetDollars, setBudgetDollars] = useState(initialDollars);
    const [budgetError, setBudgetError] = useState<string | undefined>();

    const committed = usage.spent_micros + usage.reserved_micros;
    const percentUsed =
        usage.limit_micros && usage.limit_micros > 0
            ? Math.min(100, Math.round((committed / usage.limit_micros) * 100))
            : 0;

    const saveBudget = () => {
        const trimmed = budgetDollars.trim();
        if (trimmed === '') {
            setBudgetError(undefined);
            save({ key: 'ai.monthly_budget_micros', value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setBudgetError(t('aiBudgetInvalid'));
            return;
        }
        setBudgetError(undefined);
        save({ key: 'ai.monthly_budget_micros', value: Math.round(parsed * 1_000_000) });
    };

    return (
        <RecordSection title={t('aiBudgetTitle')}>
            <div className={panelCard}>
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                    <div>
                        <p className="text-sm font-medium text-text">{t('aiUsageMonth', { month: usage.month })}</p>
                        <p className="text-xs text-text-muted">
                            {t('aiUsageBreakdown', {
                                spent: formatMicros(usage.spent_micros),
                                reserved: formatMicros(usage.reserved_micros),
                                remaining:
                                    usage.remaining_micros === null
                                        ? t('aiBudgetUnlimited')
                                        : formatMicros(usage.remaining_micros),
                            })}
                        </p>
                    </div>
                    {usage.limit_micros !== null && (
                        <span
                            className={cn(
                                'text-sm font-medium',
                                usage.limit_reached
                                    ? 'text-danger'
                                    : usage.approaching_limit
                                      ? 'text-warning'
                                      : 'text-text',
                            )}
                        >
                            {formatMicros(committed)} / {formatMicros(usage.limit_micros)}
                        </span>
                    )}
                </div>

                {usage.limit_micros !== null && usage.limit_micros > 0 && (
                    <div className="h-2 w-full overflow-hidden rounded-full bg-text/[0.08]">
                        <div
                            className={cn(
                                'h-full rounded-full transition-all',
                                usage.limit_reached
                                    ? 'bg-danger'
                                    : usage.approaching_limit
                                      ? 'bg-warning'
                                      : 'bg-accent',
                            )}
                            style={{ width: `${percentUsed}%` }}
                        />
                    </div>
                )}

                {usage.approaching_limit && !usage.limit_reached && (
                    <p role="status" className="text-xs text-warning">
                        {t('aiBudgetWarningNotice', { percent: usage.warning_percent })}
                    </p>
                )}

                {usage.uncertain_run_count > 0 && (
                    <div className="grid gap-2 rounded-xl border border-warning/25 bg-warning/[0.06] p-3">
                        <p role="status" className="text-xs font-medium text-warning">
                            {t('aiUncertainHolds', {
                                count: usage.uncertain_run_count,
                                amount: formatMicros(usage.uncertain_micros),
                            })}
                        </p>
                        {usage.uncertain_runs.length > 0 && (
                            <ul className="grid gap-1.5">
                                {usage.uncertain_runs.map((run) => (
                                    <li
                                        key={run.id}
                                        className="flex flex-wrap items-center justify-between gap-2 text-xs"
                                    >
                                        <span className="text-text-muted">
                                            {capability(run.capability)} · <bdi dir="ltr">{run.model}</bdi> (
                                            {formatMicros(run.uncertain_micros)})
                                        </span>
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            className="h-7 rounded-full px-2.5 text-xs"
                                            disabled={reconcile.pending}
                                            onClick={() =>
                                                reconcile.send({
                                                    url: `/admin/ai/runs/${run.id}/reconcile`,
                                                    method: 'post',
                                                    data: { confirmed_micros: 0 },
                                                })
                                            }
                                        >
                                            {t('aiReleaseHold')}
                                        </Button>
                                    </li>
                                ))}
                            </ul>
                        )}
                    </div>
                )}

                <Disclosure label={t('aiChangeLimit')}>
                    <div className="flex items-end gap-2">
                        <div className="min-w-0 flex-1">
                            <Field label={t('aiMonthlyLimitUsd')} error={budgetError}>
                                {(control) => (
                                    <Input
                                        dir="ltr"
                                        type="number"
                                        min="0"
                                        max="10000"
                                        step="1"
                                        value={budgetDollars}
                                        onChange={(e) => {
                                            setBudgetDollars(e.target.value);
                                            setBudgetError(undefined);
                                        }}
                                        placeholder={t('aiBudgetUnlimited')}
                                        {...control}
                                    />
                                )}
                            </Field>
                        </div>
                        <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveBudget}>
                            {c('save')}
                        </Button>
                    </div>
                    {usage.by_capability.length > 0 && (
                        <div className="border-t border-border/50 pt-3">
                            <p className="mb-2 text-xs font-medium text-text-muted">{t('aiUsageByCapability')}</p>
                            <ul className="grid gap-1.5 text-sm">
                                {usage.by_capability.map((row) => (
                                    <li key={row.capability} className="flex items-center justify-between gap-4">
                                        <span className="text-text">{capability(row.capability)}</span>
                                        <span dir="ltr" className="font-mono text-xs text-text-muted">
                                            {row.run_count} · {formatMicros(row.spent_micros)}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </div>
                    )}
                </Disclosure>
            </div>
        </RecordSection>
    );
}

function Advanced({ settings, save, disabled }: { settings: Setting[]; save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const warningRaw = settingOf(settings, 'ai.budget_warning_percent').value;
    const [warningPercent, setWarningPercent] = useState(typeof warningRaw === 'number' ? String(warningRaw) : '80');
    const [warningError, setWarningError] = useState<string | undefined>();
    const saveWarning = () => {
        const parsed = Number(warningPercent);
        if (!Number.isInteger(parsed) || parsed < 1 || parsed > 99) {
            setWarningError(t('aiWarningPercentInvalid'));
            return;
        }
        setWarningError(undefined);
        save({ key: 'ai.budget_warning_percent', value: parsed });
    };
    const modeRaw = settingOf(settings, 'ai.voice_retention_mode').value;
    const mode = typeof modeRaw === 'string' ? modeRaw : 'review_or_days';
    const audioDaysRaw = settingOf(settings, 'ai.voice_retention_days').value;
    const transcriptDaysRaw = settingOf(settings, 'ai.transcript_retention_days').value;
    const [audioDays, setAudioDays] = useState(typeof audioDaysRaw === 'number' ? String(audioDaysRaw) : '7');
    const [transcriptDays, setTranscriptDays] = useState(
        typeof transcriptDaysRaw === 'number' ? String(transcriptDaysRaw) : '7',
    );
    const [audioDaysError, setAudioDaysError] = useState<string | undefined>();
    const [transcriptDaysError, setTranscriptDaysError] = useState<string | undefined>();

    const saveDays = (
        key: 'ai.voice_retention_days' | 'ai.transcript_retention_days',
        raw: string,
        setError: (error: string | undefined) => void,
    ) => {
        const parsed = Number(raw);
        if (!Number.isInteger(parsed) || parsed < 1 || parsed > 3650) {
            setError(t('aiRetentionDaysInvalid'));
            return;
        }
        setError(undefined);
        save({ key, value: parsed });
    };

    return (
        <>
            <div className={panelCard}>
                <div className="flex items-end gap-2">
                    <div className="min-w-0 flex-1">
                        <Field label={t('aiBudgetWarningPercent')} error={warningError}>
                            {(control) => (
                                <Input
                                    dir="ltr"
                                    type="number"
                                    min="1"
                                    max="99"
                                    value={warningPercent}
                                    onChange={(e) => {
                                        setWarningPercent(e.target.value);
                                        setWarningError(undefined);
                                    }}
                                    {...control}
                                />
                            )}
                        </Field>
                    </div>
                    <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveWarning}>
                        {c('save')}
                    </Button>
                </div>
            </div>
            <RecordSection title={t('aiRetentionTitle')}>
                <div className={panelCard}>
                    <Field label={t('aiVoiceRetentionMode')}>
                        {(control) => (
                            <Select
                                value={mode}
                                disabled={disabled}
                                onValueChange={(next) => next && save({ key: 'ai.voice_retention_mode', value: next })}
                            >
                                <SelectTrigger id={control.id}>
                                    <SelectValue>{t(`aiRetentionMode_${mode}` as never)}</SelectValue>
                                </SelectTrigger>
                                <SelectContent>
                                    {RETENTION_MODES.map((candidate) => (
                                        <SelectItem key={candidate} value={candidate}>
                                            {t(`aiRetentionMode_${candidate}` as never)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                    </Field>

                    <div className="grid items-end gap-4 sm:grid-cols-2">
                        {(mode === 'review_or_days' || mode === 'days') && (
                            <div className="flex items-end gap-2">
                                <div className="min-w-0 flex-1">
                                    <Field label={t('aiVoiceRetentionDays')} error={audioDaysError}>
                                        {(control) => (
                                            <Input
                                                dir="ltr"
                                                type="number"
                                                min="1"
                                                max="3650"
                                                value={audioDays}
                                                onChange={(e) => {
                                                    setAudioDays(e.target.value);
                                                    setAudioDaysError(undefined);
                                                }}
                                                {...control}
                                            />
                                        )}
                                    </Field>
                                </div>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    className="h-9 rounded-lg px-3 text-xs"
                                    disabled={disabled}
                                    onClick={() => saveDays('ai.voice_retention_days', audioDays, setAudioDaysError)}
                                >
                                    {c('save')}
                                </Button>
                            </div>
                        )}

                        <div className="flex items-end gap-2">
                            <div className="min-w-0 flex-1">
                                <Field label={t('aiTranscriptRetentionDays')} error={transcriptDaysError}>
                                    {(control) => (
                                        <Input
                                            dir="ltr"
                                            type="number"
                                            min="1"
                                            max="3650"
                                            value={transcriptDays}
                                            onChange={(e) => {
                                                setTranscriptDays(e.target.value);
                                                setTranscriptDaysError(undefined);
                                            }}
                                            {...control}
                                        />
                                    )}
                                </Field>
                            </div>
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                className="h-9 rounded-lg px-3 text-xs"
                                disabled={disabled}
                                onClick={() =>
                                    saveDays('ai.transcript_retention_days', transcriptDays, setTranscriptDaysError)
                                }
                            >
                                {c('save')}
                            </Button>
                        </div>
                    </div>
                </div>
            </RecordSection>
        </>
    );
}

function SwitchRow({
    label,
    hint,
    checked,
    disabled,
    onChange,
}: {
    label: string;
    hint: string;
    checked: boolean;
    disabled: boolean;
    onChange: (checked: boolean) => void;
}) {
    const hintId = useId();

    return (
        <div className="flex items-center justify-between gap-6 px-4 py-4">
            <div className="grid gap-1">
                <span className="text-nav font-medium text-text">{label}</span>
                <span id={hintId} className="text-sm leading-relaxed text-text-muted">
                    {hint}
                </span>
            </div>
            <Checkbox
                aria-label={label}
                aria-describedby={hintId}
                checked={checked}
                disabled={disabled}
                onCheckedChange={onChange}
            />
        </div>
    );
}
