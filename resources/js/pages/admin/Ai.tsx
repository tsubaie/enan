import { Form, Head } from '@inertiajs/react';
import { CircleAlert, CircleCheck, CircleDashed } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { Segmented } from '@/components/Segmented';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { TextSetting, useSaveSetting, type Save } from './setting-controls';
import { settingOf, type Ai as Status, type Setting } from './types';
import { useWrite } from './write';

type Props = { ai: Status; capabilities: string[]; settings: Setting[] };

const errorCodes = ['billing', 'invalid_key', 'network', 'provider', 'rate_limit'] as const;
const featureKey = {
    'tasks.breakdown': 'aiFeature_tasks_breakdown',
    'notes.refine': 'aiFeature_notes_refine',
    'notes.suggest_tags': 'aiFeature_notes_suggest_tags',
    'notes.transcribe': 'aiFeature_notes_transcribe',
    'kpis.narrative': 'aiFeature_kpis_narrative',
} as const;
const MICROS = 1_000_000;

// ADMIN-B45, ported from Enan's AI page: the connection, then the features and the monthly limit,
// then the models. Nothing in this port calls a model yet, so these are stored choices only.
export default function Ai({ ai, capabilities, settings }: Props) {
    const t = useTranslations('admin');
    const { save, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('ai')} />
            <div className="grid gap-2">
                <Connection ai={ai} />
                {refusal}
                <Features capabilities={capabilities} settings={settings} save={save} />
                <RecordSection title={t('aiUsageMonth')}>
                    <p className="px-1 text-sm font-light text-text-muted">{t('aiNoUsage')}</p>
                </RecordSection>
                <RecordSection title={t('aiModels')}>
                    {/* ADMIN-B25: there is no catalog to pick from here, so a model is named by its OpenRouter id. */}
                    <PropertySheet>
                        <TextSetting
                            setting={settingOf(settings, 'ai.model.default')}
                            save={save}
                            label={t('aiDefaultModel')}
                        />
                        <TextSetting
                            setting={settingOf(settings, 'ai.model.fast')}
                            save={save}
                            label={t('aiFastModel')}
                        />
                        <TextSetting
                            setting={settingOf(settings, 'ai.model.transcription')}
                            save={save}
                            label={t('aiTranscriptionModel')}
                        />
                    </PropertySheet>
                </RecordSection>
                <p className="px-1 text-sm font-light text-text-muted">{t('aiTranscriptionDisclosure')}</p>
            </div>
        </>
    );
}

Ai.layout = adminLayout;

export function Connection({ ai }: { ai: Status }) {
    const t = useTranslations('admin');
    const { send, pending } = useWrite();
    const { state, error } = ai.connection;
    const ok = state === 'ok';
    const failed = state === 'failed';
    const Icon = ok ? CircleCheck : failed ? CircleAlert : CircleDashed;

    return (
        <RecordSection title={t('aiConnection')}>
            <PropertySheet>
                <Property label={t('aiStatus')}>
                    <span className="flex min-w-0 items-center gap-3">
                        <span
                            className={cn(
                                'inline-flex items-center gap-1.5 text-sm',
                                ok ? 'text-success' : failed ? 'text-danger' : 'text-text-muted',
                            )}
                        >
                            <Icon className="size-4" aria-hidden={true} />
                            {ok ? t('connected') : failed ? t('aiConnectionFailed') : t('aiNotTested')}
                        </span>
                        <Button
                            variant="secondary"
                            size="sm"
                            className="ms-auto px-3 font-light"
                            disabled={pending || ai.source === 'none'}
                            onClick={() => send({ url: '/admin/ai/test', method: 'post' })}
                        >
                            {t('testConnection')}
                        </Button>
                    </span>
                </Property>
                <KeyRow source={ai.source} />
            </PropertySheet>
            {failed && (
                <p className="px-1 text-sm font-light text-danger">
                    {t(`aiError_${errorCodes.find((code) => code === error) ?? 'provider'}`)}
                </p>
            )}
        </RecordSection>
    );
}

// ADMIN-B24: the key is typed and sent; the page is only ever told where the key in use comes from.
function KeyRow({ source }: { source: Status['source'] }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const remove = useWrite();
    const [editing, setEditing] = useState(false);
    const [typed, setTyped] = useState(false);

    return (
        <Property label={t('aiKey')}>
            {source === 'none' || editing ? (
                <Form
                    action="/admin/ai/key"
                    method="put"
                    className="flex min-w-0 flex-wrap items-center gap-2 py-1"
                    options={{ preserveScroll: true }}
                    resetOnSuccess
                    onSuccess={() => setEditing(false)}
                >
                    {({ processing }) => (
                        <>
                            <Input
                                name="api_key"
                                type="password"
                                autoComplete="new-password"
                                dir="ltr"
                                aria-label={t('aiKey')}
                                placeholder={t('aiKeyPlaceholder')}
                                required
                                minLength={8}
                                maxLength={512}
                                className="min-w-0 flex-1"
                                onChange={(event) => setTyped(event.target.value.trim() !== '')}
                            />
                            <Button type="submit" size="sm" className="px-3" disabled={processing || !typed}>
                                {c('save')}
                            </Button>
                        </>
                    )}
                </Form>
            ) : (
                <span className="flex min-w-0 items-center gap-2">
                    <span className="text-sm font-light">
                        {source === 'saved' ? t('aiKeyStored') : t('aiKeyFromServer')}
                    </span>
                    <Button
                        variant="secondary"
                        size="sm"
                        className="ms-auto px-3 font-light"
                        onClick={() => setEditing(true)}
                    >
                        {t('aiReplace')}
                    </Button>
                    {source === 'saved' && (
                        <Button
                            variant="ghost"
                            size="sm"
                            className="px-3 font-light text-danger hover:text-danger"
                            disabled={remove.pending}
                            onClick={() => remove.send({ url: '/admin/ai/key', method: 'delete' })}
                        >
                            {t('aiRemove')}
                        </Button>
                    )}
                </span>
            )}
        </Property>
    );
}

function Features({ capabilities, settings, save }: { capabilities: string[]; settings: Setting[]; save: Save }) {
    const t = useTranslations('admin');
    const enabled = settingOf(settings, 'ai.enabled_capabilities');
    const on = Array.isArray(enabled.value) ? (enabled.value as string[]) : [];
    const limit = settingOf(settings, 'ai.monthly_budget_micros');

    return (
        <RecordSection title={t('aiFeatures')}>
            <PropertySheet>
                {capabilities.map((capability) => {
                    const label =
                        capability in featureKey ? t(featureKey[capability as keyof typeof featureKey]) : capability;

                    return (
                        <Property key={capability} label={label}>
                            <Segmented
                                label={label}
                                value={on.includes(capability) ? 'on' : 'off'}
                                options={[
                                    { value: 'on', label: t('aiOn') },
                                    { value: 'off', label: t('aiOff') },
                                ]}
                                onChange={(next) =>
                                    save({
                                        key: enabled.key,
                                        value:
                                            next === 'on'
                                                ? [...on, capability]
                                                : on.filter((value) => value !== capability),
                                    })
                                }
                            />
                        </Property>
                    );
                })}
                <LimitRow
                    value={typeof limit.value === 'number' ? limit.value : null}
                    commit={(value) => save({ key: limit.key, value })}
                />
            </PropertySheet>
        </RecordSection>
    );
}

function LimitRow({ value, commit }: { value: number | null; commit: (next: number | null) => void }) {
    const t = useTranslations('admin');
    const shown = value === null ? '' : (value / MICROS).toString();
    const [draft, setDraft] = useState(shown);
    const [seen, setSeen] = useState(shown);

    if (seen !== shown) {
        setSeen(shown);
        setDraft(shown);
    }

    return (
        <Property label={t('aiLimit')}>
            <span className="flex items-center gap-2">
                <Input
                    aria-label={t('aiLimit')}
                    dir="ltr"
                    type="number"
                    inputMode="decimal"
                    min={0.01}
                    step={0.01}
                    placeholder={t('aiNoLimit')}
                    value={draft}
                    className="w-36 text-start tabular-nums"
                    onChange={(event) => setDraft(event.target.value)}
                    onBlur={() => {
                        if (draft === shown) {
                            return;
                        }

                        if (!draft.trim()) {
                            return commit(null);
                        }

                        const next = Math.round(Number(draft) * 100) * (MICROS / 100);

                        if (next !== value && Number.isFinite(next) && next > 0 && next <= 1e15) {
                            commit(next);
                        } else {
                            setDraft(shown);
                        }
                    }}
                />
                <span className="text-sm font-light text-text-muted">{t('aiLimitUnit')}</span>
            </span>
        </Property>
    );
}
