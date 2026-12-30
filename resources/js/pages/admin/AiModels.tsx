import { Form, usePage } from '@inertiajs/react';
import { CircleCheck, Mic, PenLine, Plus, Search, Sparkles } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';
import { cn } from '@/lib/cn';

import {
    ALL_PROVIDERS,
    isSelfHosted,
    PROVIDER_LABELS,
    RECOMMENDED_PROVIDERS,
    TextAction,
    useAiErrorLabel,
} from './ai-parts';
import type {
    AiModality,
    AiOverview,
    AiProviderId,
    AiSlotId,
    ConnectionStatus,
    QualifiedModel,
    SlotStatus,
} from './ai-types';
import { panel } from './types';
import { useWrite } from './write';

const PROVIDERS_BY_MODALITY: Record<AiModality, AiProviderId[]> = {
    text: ['openrouter', 'openai', 'anthropic', 'gemini', 'ollama', 'openai_compatible'],
    speech: ['openai', 'gemini', 'elevenlabs', 'openai_compatible'],
    embedding: ['openai', 'gemini', 'openrouter', 'ollama', 'openai_compatible'],
};

// Chooses "type a model ID" for a self-hosted server, whose list may not hold everything it serves.
const CUSTOM_MODEL = '__custom__';

/** AI-B02: the connected providers, and one form to add another. */
export function Providers({
    ai,
    adding,
    setAdding,
}: {
    ai: AiOverview;
    adding: boolean;
    setAdding: (adding: boolean) => void;
}) {
    const t = useTranslations('admin');
    const more = ai.connections.length < ALL_PROVIDERS.length;
    const followed = RECOMMENDED_PROVIDERS.every((each) => ai.connections.some(({ provider }) => provider === each));

    return (
        <RecordSection title={t('aiProviders')}>
            <div className={panel}>
                {ai.connections.map((connection) => (
                    <ProviderRow key={connection.provider} connection={connection} />
                ))}
                {more && (
                    <div className="grid gap-3 px-4 py-3">
                        {ai.connections.length === 0 && <p className="text-sm text-text-muted">{t('aiNoProviders')}</p>}
                        {(adding || !followed) && (
                            <p className="flex items-start gap-3 rounded-xl bg-accent/10 p-3 text-sm leading-relaxed text-text">
                                <Sparkles className="mt-0.5 size-4 shrink-0 text-accent" aria-hidden={true} />
                                {t('aiProviderAdvice')}
                            </p>
                        )}
                        {adding ? (
                            <ConnectForm
                                connected={ai.connections.map((each) => each.provider)}
                                done={() => setAdding(false)}
                                cancel={ai.connections.length > 0 ? () => setAdding(false) : undefined}
                            />
                        ) : (
                            <TextAction onClick={() => setAdding(true)}>
                                <Plus className="size-4" aria-hidden={true} />
                                {t('aiAddProvider')}
                            </TextAction>
                        )}
                    </div>
                )}
            </div>
        </RecordSection>
    );
}

// AI-B02: a connected provider. Its key is never shown, only replaced or forgotten.
function ProviderRow({ connection }: { connection: ConnectionStatus }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const remove = useWrite();
    const [open, setOpen] = useState(false);
    const [removing, setRemoving] = useState(false);
    const name = PROVIDER_LABELS[connection.provider];
    const problem = connection.credentials_unreadable ? 'credentials' : connection.endpoint_blocked_reason;

    return (
        <div className="grid gap-4 px-4 py-3">
            <div className="flex items-center gap-3">
                <span className="grid min-w-0 flex-1 gap-0.5">
                    <span className="text-nav font-medium text-text">{name}</span>
                    {problem ? (
                        <span className="text-xs text-danger">{errorFor(problem, t('aiDestinationUnusable'))}</span>
                    ) : (
                        <span className="flex items-center gap-1.5 text-xs text-success">
                            <CircleCheck className="size-3.5 shrink-0" aria-hidden={true} />
                            {t('aiConnected')}
                        </span>
                    )}
                </span>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-expanded={open}
                    aria-label={t('aiManageNamed', { name })}
                    onClick={() => {
                        setOpen(!open);
                        setRemoving(false);
                    }}
                >
                    {open ? c('close') : t('aiManage')}
                </Button>
            </div>
            {open && !removing && (
                <div className="grid gap-2">
                    <ConnectForm connection={connection} done={() => setOpen(false)} />
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="-ms-3 justify-self-start text-danger"
                        onClick={() => setRemoving(true)}
                    >
                        {t('aiRemoveNamed', { name })}
                    </Button>
                </div>
            )}
            {open && removing && (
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
                    <Button type="button" variant="ghost" size="sm" onClick={() => setRemoving(false)}>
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
                                                    {RECOMMENDED_PROVIDERS.includes(each) && (
                                                        <span className="rounded-full bg-accent/15 px-2 py-0.5 text-xs font-medium text-accent">
                                                            {t('aiModelRecommended')}
                                                        </span>
                                                    )}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                            </Field>
                        )}
                        <Field
                            label={selfHosted ? t('aiApiKeyOptional') : t(connection ? 'aiNewApiKey' : 'aiApiKey')}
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
                            {processing ? t('aiConnecting') : t(connection ? 'aiReplaceKey' : 'aiConnect')}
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

type Trouble = { text: string; bad: boolean };

function TroubleNote({ trouble }: { trouble: Trouble | null }) {
    return (
        trouble && (
            <p role="status" className={cn('text-xs', trouble.bad ? 'text-danger' : 'text-warning')}>
                {trouble.text}
            </p>
        )
    );
}

/** What needs an administrator's eye about a chosen model, worst first. */
function useTrouble(ai: AiOverview, localOnly: boolean) {
    const t = useTranslations('admin');
    const errorFor = useAiErrorLabel();

    return (slot: SlotStatus | undefined): Trouble | null => {
        if (!slot?.configured) return null;
        const model = ai.catalog.find(
            (each) => each.modality === slot.modality && each.provider === slot.provider && each.model === slot.model,
        );
        const problem = slot.credentials_unreadable ? 'credentials' : slot.endpoint_blocked_reason;
        const say = (text: string | undefined, bad: boolean) => ({ text: text ?? '', bad });

        if (problem) return say(errorFor(problem, t('aiDestinationUnusable')), true);
        if (slot.last_test_ok === false) {
            return say(errorFor(slot.last_test_error ?? undefined, t('aiTestFailed')) ?? t('aiTestFailed'), true);
        }
        if (localOnly && !slot.is_local) return say(t('aiBlockedByLocalOnly'), false);
        if (!model && !isSelfHosted(slot.provider ?? 'ollama')) return say(t('aiModelUnlisted'), false);
        if (model?.retires_on) return say(t('aiModelRetires', { date: model.retires_on }), false);
        return null;
    };
}

// AI-B02, AI-B03: what a model is for and which one does it, in a line that opens to change it or add a backup.
export function Job({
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
    const c = useTranslations('common');
    const troubleWith = useTrouble(ai, localOnly);
    const [open, setOpen] = useState(false);
    const [addingBackup, setAddingBackup] = useState(false);
    const slotOf = (id: AiSlotId) => ai.slots.find((slot) => slot.slot === id);
    const primary = slotOf(`${modality}_primary`);
    const backup = modality === 'embedding' ? undefined : slotOf(`${modality}_fallback`);
    const providers = ai.connections
        .map((each) => each.provider)
        .filter((provider) => PROVIDERS_BY_MODALITY[modality].includes(provider));
    const backupInUse = Boolean(backup?.configured && failover);
    const showBackup = addingBackup || backupInUse;
    const trouble = troubleWith(primary);
    const backupTrouble = backupInUse ? troubleWith(backup) : null;
    const model = ai.catalog.find(
        (each) => each.modality === modality && each.provider === primary?.provider && each.model === primary.model,
    );
    const name = t(`aiJob_${modality}`);
    const Icon = modality === 'text' ? PenLine : modality === 'speech' ? Mic : Search;

    return (
        <section aria-label={name} className="grid gap-4 p-4">
            <div className="flex items-center gap-4">
                <span
                    aria-hidden={true}
                    className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent"
                >
                    <Icon className="size-5" />
                </span>
                <div className="grid min-w-0 flex-1 gap-0.5">
                    <h4 className="text-nav font-medium text-text">{name}</h4>
                    <p className="text-sm break-words text-text-muted">
                        {primary?.configured && primary.provider ? (
                            <>
                                <bdi>{model?.label ?? primary.model}</bdi> · {PROVIDER_LABELS[primary.provider]}
                            </>
                        ) : (
                            t(`${providers.length > 0 ? 'aiJobHint' : 'aiJobNeeds'}_${modality}`)
                        )}
                    </p>
                    {!open && <TroubleNote trouble={trouble} />}
                    {!open && backupTrouble && (
                        <TroubleNote
                            trouble={{ ...backupTrouble, text: t('aiBackupTrouble', { problem: backupTrouble.text }) }}
                        />
                    )}
                </div>
                {providers.length === 0 ? (
                    <Button type="button" variant="ghost" size="sm" onClick={addProvider}>
                        {t('aiAddProvider')}
                    </Button>
                ) : (
                    <Button
                        type="button"
                        variant={primary?.configured || open ? 'ghost' : 'outline'}
                        size="sm"
                        aria-expanded={open}
                        aria-label={t(primary?.configured ? 'aiChangeNamed' : 'aiChooseNamed', { name })}
                        onClick={() => setOpen(!open)}
                    >
                        {open ? c('close') : t(primary?.configured ? 'aiChange' : 'aiChoose')}
                    </Button>
                )}
            </div>
            {open && providers.length > 0 && (
                <div className="grid gap-4">
                    {primary && (
                        <ModelChoice
                            key={`${primary.updated_at}-${primary.last_tested_at}`}
                            label={t(`aiSlot_${primary.slot}`)}
                            slot={primary}
                            trouble={trouble}
                            providers={providers}
                            catalog={ai.catalog}
                        />
                    )}
                    {backup && showBackup && (
                        <ModelChoice
                            key={`${backup.updated_at}-${backup.last_tested_at}`}
                            label={t(`aiSlot_${backup.slot}`)}
                            hint={t('aiBackupHint')}
                            slot={backup}
                            trouble={backupTrouble}
                            providers={providers}
                            catalog={ai.catalog}
                            onRemoved={() => setAddingBackup(false)}
                        />
                    )}
                    {primary?.configured && backup && !showBackup && (
                        <TextAction onClick={() => setAddingBackup(true)}>
                            <Plus className="size-4" aria-hidden={true} />
                            {t('aiAddBackup')}
                        </TextAction>
                    )}
                </div>
            )}
        </section>
    );
}

// The provider narrows the list; the model is saved as soon as it is chosen.
function ModelChoice({
    label,
    hint,
    slot,
    trouble,
    providers,
    catalog,
    onRemoved,
}: {
    label: string;
    hint?: string;
    slot: SlotStatus;
    trouble: Trouble | null;
    providers: AiProviderId[];
    catalog: QualifiedModel[];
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
    const flash = usePage().flash as { ai_test_ok?: { slot?: string } } | undefined;
    const failed =
        test.errors.ai_test ?? (slot.last_test_ok === false ? (slot.last_test_error ?? undefined) : undefined);
    const passed = saved && !failed && (flash?.ai_test_ok?.slot === slot.slot || slot.last_test_ok === true);

    return (
        <div role="group" aria-label={label} className="grid gap-3 border-t border-border/50 pt-4">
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

            {saved && <TroubleNote trouble={trouble} />}

            {test.errors.ai_test && slot.last_test_ok !== false && (
                <p role="alert" className="text-xs text-danger">
                    {errorFor(test.errors.ai_test, t('aiTestFailed'))}
                </p>
            )}

            {(onRemoved || (slot.configured && saved)) && (
                <div className="flex flex-wrap items-center gap-2">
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
