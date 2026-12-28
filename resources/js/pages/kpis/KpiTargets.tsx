import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { SaveError, useAction } from '@/entity/adapter/useAction';

import { AmountInput } from './KpiReadings';
import { useKpiLabels } from './labels';
import { periodOf, periodsPerYear } from './periods';
import type { KpiRecord } from './types';

export type TargetFocus = { year: number; period: number; seq: number };

type Props = { kpi: KpiRecord; today: string; editable: boolean; focusTarget?: TargetFocus | null };

type SaveState = 'idle' | 'saving' | 'saved';

const keyOf = (year: number, period: number) => `${year}-${period}`;
/** Nothing typed takes the target back; what is not a number is NaN. */
const amountOf = (typed: string) => {
    const value = typed.trim() === '' ? null : Number(typed);

    return value !== null && !Number.isFinite(value) ? Number.NaN : value;
};
const without = <T,>(values: Record<string, T>, key: string) =>
    Object.fromEntries(Object.entries(values).filter(([held]) => held !== key));

// Ported from Enan's KpiTargets (KPIS-B08): one year at a time, a field a period, each saved when it
// is left, as the rest of the record is. Clearing a field takes that period's target back.
export function KpiTargets({ kpi, today, editable, focusTarget }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const labels = useKpiLabels();
    const act = useAction('kpis');
    const container = useRef<HTMLDivElement>(null);
    const periods = Array.from({ length: periodsPerYear(kpi.frequency) }, (_, index) => index + 1);
    const [frequency, setFrequency] = useState(kpi.frequency);
    const [year, setYear] = useState(periodOf(today, kpi.frequency).year);
    /** What is typed and not yet saved; a period that is not here shows its saved target. */
    const [drafts, setDrafts] = useState<Record<string, string>>({});
    const [refused, setRefused] = useState<Record<string, boolean>>({});
    /** Saves that failed. Each stays marked on its own field, so another field's "Saved" never speaks for it. */
    const [unsaved, setUnsaved] = useState<Record<string, boolean>>({});
    const [state, setState] = useState<SaveState>('idle');
    const [lastFocusSeq, setLastFocusSeq] = useState(0);
    // One write at a time, so an older answer never lands over a newer one.
    const line = useRef<Promise<void>>(Promise.resolve());
    const waiting = useRef(0);
    // An answer comes back later than it was asked for, and is judged by what the field holds by then.
    const typed = useRef(drafts);
    useEffect(() => {
        typed.current = drafts;
    }, [drafts]);

    if (frequency !== kpi.frequency) {
        setFrequency(kpi.frequency);
        setDrafts({});
        setRefused({});
        setUnsaved({});
    }
    if (focusTarget && focusTarget.seq !== lastFocusSeq) {
        setLastFocusSeq(focusTarget.seq);
        setYear(focusTarget.year);
    }
    useEffect(() => {
        if (!focusTarget || !editable) {
            return;
        }
        const field = container.current?.querySelector<HTMLInputElement>(`input[name="target_${focusTarget.period}"]`);
        field?.focus();
    }, [focusTarget, editable]);
    // EP-B10: "Saved" is said for two seconds.
    useEffect(() => {
        if (state !== 'saved') {
            return;
        }

        const timer = setTimeout(() => setState('idle'), 2000);

        return () => clearTimeout(timer);
    }, [state]);

    const savedValue = (period: number) => {
        const match = kpi.targets.find((target) => target.year === year && target.period === period);

        return match ? String(match.target_value) : '';
    };
    const forget = (key: string) => {
        setDrafts((before) => without(before, key));
        setRefused((before) => without(before, key));
        setUnsaved((before) => without(before, key));
    };
    const refuse = (key: string) => setRefused((before) => ({ ...before, [key]: true }));
    const send = (key: string, draft: string, value: number | null) => {
        const [at, period] = key.split('-').map(Number);

        waiting.current += 1;
        setState('saving');
        setUnsaved((before) => without(before, key));
        line.current = line.current
            .then(() => act('put', `/kpis/${kpi.id}/targets`, { items: [{ year: at, period, target_value: value }] }))
            .then(
                () => {
                    // What was typed since then is a newer edit, and stays.
                    if (typed.current[key] === draft) {
                        forget(key);
                    }
                },
                (error: unknown) => {
                    if (typed.current[key] !== draft) {
                        return;
                    }

                    if (error instanceof SaveError && error.kind === 'invalid') {
                        refuse(key);
                    } else {
                        setUnsaved((before) => ({ ...before, [key]: true }));
                    }
                },
            )
            .then(() => {
                waiting.current -= 1;
                setState(waiting.current > 0 ? 'saving' : 'saved');
            });
    };
    const save = (period: number) => {
        const key = keyOf(year, period);
        const draft = drafts[key];

        if (draft === undefined) {
            return;
        }

        const value = amountOf(draft);

        if (Number.isNaN(value)) {
            refuse(key);

            return;
        }

        const saved = savedValue(period);

        // Nothing is waiting to change it, so what is saved is what is typed.
        if (waiting.current === 0 && value === (saved === '' ? null : Number(saved))) {
            forget(key);

            return;
        }

        send(key, draft, value);

        // The connection may be back, so what failed before goes again with it.
        for (const other of Object.keys(unsaved)) {
            const held = drafts[other];
            const amount = held === undefined ? Number.NaN : amountOf(held);

            // NaN would be sent as null, which removes the target.
            if (other !== key && held !== undefined && !Number.isNaN(amount)) {
                send(other, held, amount);
            }
        }
    };
    const pick = (next: number) => {
        // EP-B11: a field that cannot be saved as it stands holds the reader on it.
        const invalid = container.current?.querySelector<HTMLElement>('[aria-invalid="true"]');

        if (invalid) {
            invalid.focus();
        } else {
            setYear(next);
        }
    };

    const failed = Object.keys(unsaved).length > 0;

    if (!editable) {
        return <TargetsRead kpi={kpi} periods={periods} />;
    }

    return (
        <div ref={container}>
            <div className="@container grid gap-4 rounded-2xl bg-text/[0.03] p-4 ring-1 ring-text/[0.08]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div
                        role="group"
                        aria-label={t('year')}
                        className="inline-flex items-center gap-0.5 rounded-full bg-text/[0.05] p-0.5 ring-1 ring-text/10"
                    >
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t('previousYear')}
                            className="size-7 rounded-full px-0 text-text-muted hover:text-text"
                            onClick={() => pick(year - 1)}
                        >
                            <ChevronLeft className="size-4 rtl:rotate-180" aria-hidden={true} />
                        </Button>
                        {/* The figure is what changes when an arrow is pressed, so it is what is announced. */}
                        <span role="status" className="min-w-14 text-center text-xs font-semibold tabular-nums">
                            {labels.year(year)}
                        </span>
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t('nextYear')}
                            className="size-7 rounded-full px-0 text-text-muted hover:text-text"
                            onClick={() => pick(year + 1)}
                        >
                            <ChevronRight className="size-4 rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </div>
                    {/* The targets stay where they are once saved, so the save itself is said. */}
                    <span role="status" className="text-xs text-text-muted empty:hidden">
                        {state === 'saving' && common('saving')}
                        {state === 'saved' && !failed && Object.keys(refused).length === 0 && common('saved')}
                    </span>
                </div>
                <div
                    className={
                        periods.length === 1
                            ? 'grid max-w-48 gap-3'
                            : 'grid grid-cols-2 items-start gap-3 @sm:grid-cols-4'
                    }
                >
                    {periods.map((period) => {
                        const key = keyOf(year, period);

                        return (
                            <Field
                                key={key}
                                label={labels.periodShort(period, kpi.frequency)}
                                error={
                                    refused[key]
                                        ? errors('validation_failed')
                                        : unsaved[key]
                                          ? common('saveFailed')
                                          : undefined
                                }
                            >
                                {(control) => (
                                    <AmountInput
                                        {...control}
                                        name={`target_${period}`}
                                        unit={kpi.unit}
                                        className="w-full"
                                        value={drafts[key] ?? savedValue(period)}
                                        onChange={(event) => {
                                            const { value } = event.target;

                                            setDrafts((before) => ({ ...before, [key]: value }));
                                            setRefused((before) => without(before, key));
                                        }}
                                        onBlur={() => save(period)}
                                        onKeyDown={(event) => {
                                            if (event.key === 'Enter') {
                                                event.currentTarget.blur();
                                            } else if (event.key === 'Escape' && (refused[key] || unsaved[key])) {
                                                // A figure that did not save is taken back; any other is saved as the field is left.
                                                event.stopPropagation();
                                                forget(key);
                                            }
                                        }}
                                    />
                                )}
                            </Field>
                        );
                    })}
                </div>
                <p className="text-[0.6875rem] text-text-muted/75">
                    {t('targetsHint', { unit: labels.unit(kpi.unit).toLocaleLowerCase() })}
                </p>
            </div>
        </div>
    );
}

// A KPI in the trash is read, not written: its targets as a table, a year a row.
function TargetsRead({ kpi, periods }: { kpi: KpiRecord; periods: number[] }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const years = [...new Set(kpi.targets.map((target) => target.year))].toSorted((a, b) => a - b);

    if (kpi.targets.length === 0) {
        return <p className="px-2 text-sm text-text-muted">{t('noTargets')}</p>;
    }

    return (
        <div className="overflow-x-auto rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
            <table className="w-full border-collapse text-sm">
                <caption className="sr-only">{t('targetsCaption', { name: kpi.name })}</caption>
                <thead className="bg-text/[0.03] text-[0.6875rem] font-medium text-text-muted/80">
                    <tr>
                        <th scope="col" className="px-3.5 py-2.5 text-start font-medium">
                            {t('year')}
                        </th>
                        {periods.map((period) => (
                            <th key={period} scope="col" className="px-3.5 py-2.5 text-end font-medium">
                                {labels.periodShort(period, kpi.frequency)}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody className="divide-y divide-text/[0.06]">
                    {years.map((row) => (
                        <tr key={row} className="transition-colors hover:bg-text/[0.04]">
                            <th
                                scope="row"
                                className="px-3.5 py-2.5 text-start text-xs font-medium text-text-muted/90 tabular-nums"
                            >
                                {labels.year(row)}
                            </th>
                            {periods.map((period) => {
                                const target = kpi.targets.find((item) => item.year === row && item.period === period);

                                return (
                                    <td
                                        key={period}
                                        className="px-3.5 py-2.5 text-end text-[0.8125rem] font-semibold whitespace-nowrap tabular-nums"
                                    >
                                        {target ? (
                                            labels.value(target.target_value, kpi.unit)
                                        ) : (
                                            <span className="font-normal text-text-muted">{t('unset')}</span>
                                        )}
                                    </td>
                                );
                            })}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}
