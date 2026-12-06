import { Form, Head } from '@inertiajs/react';
import { ChevronDown, ChevronUp, Trash2 } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { useNotice } from '@/components/Toast';
import { write } from '@/entity/adapter/write';
import { adminLayout } from '@/layouts/AdminLayout';

import { KpiThresholds } from './KpiThresholds';
import { panel, type Setting } from './types';

type Objective = { id: string; revision: number; name: string; kpi_count: number };

type Props = { objectives: Objective[]; settings: Setting[] };

// Ported from Enan's ObjectivesAdmin (KPIS-B06): what the scorecard is organised by. An objective
// is added by name, renamed where it is read, moved one place at a time, and deleted; deleting one
// keeps its KPIs.
export default function Objectives({ objectives, settings }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const notice = useNotice();
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const send = (method: 'patch' | 'put' | 'delete', url: string, data: Record<string, unknown>) => {
        setBusy(true);
        setFailed(false);

        return write(method, url, data, ['objectives']).finally(() => setBusy(false));
    };
    const change = (method: 'patch' | 'delete', row: Objective, data: Record<string, unknown>) =>
        void send(method, `/admin/objectives/${row.id}`, { revision: row.revision, ...data }).catch(() =>
            setFailed(true),
        );
    // The two that change places, in their new order: they take the places they held.
    const swap = (first: Objective, second: Objective) =>
        void send('put', '/admin/objectives/order', { ids: [first.id, second.id] }).then(
            () => notice(common('orderSaved')),
            () => notice(common('orderNotSaved')),
        );

    return (
        <>
            <Head title={t('objectives')} />
            <section className="mb-8 grid max-w-3xl content-start gap-4">
                <p className="text-sm font-light text-text-muted">{t('objectivesIntro')}</p>
                {failed && <ErrorPanel>{common('error')}</ErrorPanel>}
                <Form
                    action="/admin/objectives"
                    method="post"
                    className="entity-glass glass-static grid gap-3 rounded-2xl border border-border/60 bg-bg/50 p-4"
                    options={{ preserveScroll: true, only: ['objectives'] }}
                    resetOnSuccess={true}
                >
                    {({ errors, processing }) => (
                        <div className="flex flex-wrap items-end gap-3">
                            <div className="min-w-0 flex-1">
                                <Field
                                    label={t('newObjective')}
                                    error={errors.name ? common('nameRequired') : undefined}
                                >
                                    {(control) => <Input {...control} name="name" required={true} maxLength={500} />}
                                </Field>
                            </div>
                            <Button
                                type="submit"
                                size="sm"
                                className="h-9 rounded-full px-4 text-xs"
                                disabled={processing}
                            >
                                {common('create')}
                            </Button>
                        </div>
                    )}
                </Form>
                {objectives.length === 0 && <p className="text-sm text-text-muted">{t('noObjectives')}</p>}
                <ul className={`${panel} empty:hidden`}>
                    {objectives.map((row, index) => {
                        const before = objectives[index - 1];
                        const after = objectives[index + 1];

                        return (
                            <li
                                key={row.id}
                                className="property-quiet flex items-center gap-2 px-4 py-2 transition-colors hover:bg-text/[0.02]"
                            >
                                <Input
                                    // Re-based whenever the saved name changes.
                                    key={row.name}
                                    aria-label={t('name')}
                                    maxLength={500}
                                    defaultValue={row.name}
                                    className="min-w-0 flex-1 text-sm"
                                    onBlur={(event) => {
                                        const name = event.target.value.trim();

                                        if (name && name !== row.name) {
                                            change('patch', row, { name });
                                        }
                                    }}
                                />
                                <span className="inline-flex h-6 shrink-0 items-center rounded-full bg-text/[0.06] px-2.5 text-xs text-text-muted tabular-nums">
                                    {t('kpiCount', { count: row.kpi_count })}
                                </span>
                                <Move
                                    label={t('moveUp', { name: row.name })}
                                    disabled={busy || !before}
                                    run={() => before && swap(row, before)}
                                >
                                    <ChevronUp className="size-4" aria-hidden={true} />
                                </Move>
                                <Move
                                    label={t('moveDown', { name: row.name })}
                                    disabled={busy || !after}
                                    run={() => after && swap(after, row)}
                                >
                                    <ChevronDown className="size-4" aria-hidden={true} />
                                </Move>
                                <Button
                                    variant="ghost"
                                    size="icon-sm"
                                    className="text-danger"
                                    disabled={busy}
                                    aria-label={t('deleteObjective', { name: row.name })}
                                    onClick={() => change('delete', row, {})}
                                >
                                    <Trash2 className="size-4" aria-hidden={true} />
                                </Button>
                            </li>
                        );
                    })}
                </ul>
            </section>
            <KpiThresholds settings={settings} />
        </>
    );
}

type MoveProps = { label: string; disabled: boolean; run: () => void; children: ReactNode };

function Move({ label, disabled, run, children }: MoveProps) {
    return (
        <Button variant="ghost" size="icon-sm" disabled={disabled} aria-label={label} onClick={run}>
            {children}
        </Button>
    );
}

Objectives.layout = adminLayout;
