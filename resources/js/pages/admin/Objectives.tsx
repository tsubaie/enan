import { Form, Head, Link } from '@inertiajs/react';
import { ChevronDown, ChevronUp, Trash2 } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { useNotice } from '@/components/Toast';
import { write } from '@/entity/adapter/write';
import { AppShell, ShellTitle } from '@/layouts/AppShell';

type Objective = { id: string; revision: number; name: string; description: string | null; kpi_count: number };

type Props = { objectives: Objective[] };

// Ported from Enan's ObjectivesAdmin (KPIS-B06): what the scorecard is organised by. An objective
// is added by name, renamed where it is read, moved one place at a time, and deleted; deleting one
// keeps its KPIs.
export default function Objectives({ objectives }: Props) {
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
            <ShellTitle>{t('objectives')}</ShellTitle>
            <section className="grid max-w-3xl content-start gap-4 p-4 lg:p-8">
                <Link
                    href="/kpis"
                    className="justify-self-start text-sm text-text-muted underline-offset-4 hover:underline"
                >
                    {common('back')}
                </Link>
                <p className="text-sm font-light text-text-muted">{t('objectivesIntro')}</p>
                {failed && <ErrorPanel>{common('error')}</ErrorPanel>}
                <Form
                    action="/admin/objectives"
                    method="post"
                    className="grid gap-3"
                    options={{ preserveScroll: true, only: ['objectives'] }}
                    resetOnSuccess={true}
                >
                    {({ errors, processing }) => (
                        <div className="flex flex-wrap items-end gap-3">
                            <Field label={t('newObjective')} error={errors.name ? common('nameRequired') : undefined}>
                                {(control) => <Input {...control} name="name" required={true} maxLength={500} />}
                            </Field>
                            <Button type="submit" disabled={processing}>
                                {common('create')}
                            </Button>
                        </div>
                    )}
                </Form>
                {objectives.length === 0 && <p className="text-sm text-text-muted">{t('noObjectives')}</p>}
                <ul className="divide-y divide-border/70 overflow-hidden rounded-xl border bg-bg/50 empty:hidden">
                    {objectives.map((row, index) => {
                        const before = objectives[index - 1];
                        const after = objectives[index + 1];

                        return (
                            <li key={row.id} className="property-quiet flex items-center gap-2 px-3 py-1.5">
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
                                <span className="w-20 shrink-0 text-xs font-light text-text-muted">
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

Objectives.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
