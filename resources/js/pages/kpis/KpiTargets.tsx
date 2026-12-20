import { Form } from '@inertiajs/react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';

import { AmountInput } from './KpiReadings';
import { useKpiLabels } from './labels';
import { periodOf, periodsPerYear } from './periods';
import type { KpiRecord, Target } from './types';

export type TargetFocus = { year: number; period: number; seq: number };

type Props = { kpi: KpiRecord; today: string; editable: boolean; focusTarget?: TargetFocus | null };

const valuesFor = (targets: Target[], year: number, periods: number[]) =>
    periods.map((period) => {
        const match = targets.find((target) => target.year === year && target.period === period);

        return match ? String(match.target_value) : '';
    });

/** What the form sends: every period of the year, an empty one as null, which takes its target back. */
export function targetItems(data: Record<string, unknown>, periods: number[]) {
    return {
        items: periods.map((period) => {
            const field = data[`target_${period}`];
            const typed = typeof field === 'string' ? field.trim() : '';
            // What is not a number is sent as typed, so the server refuses it instead of reading it as empty.
            const value = Number.isFinite(Number(typed)) ? Number(typed) : typed;

            return { year: Number(data.year), period, target_value: typed === '' ? null : value };
        }),
    };
}

// Ported from Enan's KpiTargets (KPIS-B08): one year at a time, a field a period, saved together.
// Clearing a field and saving removes that period's target.
export function KpiTargets({ kpi, today, editable, focusTarget }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const labels = useKpiLabels();
    const container = useRef<HTMLDivElement>(null);
    const periods = Array.from({ length: periodsPerYear(kpi.frequency) }, (_, index) => index + 1);
    const [frequency, setFrequency] = useState(kpi.frequency);
    const [year, setYear] = useState(periodOf(today, kpi.frequency).year);
    const [draft, setDraft] = useState(() => valuesFor(kpi.targets, year, periods));
    const [lastFocusSeq, setLastFocusSeq] = useState(0);
    if (frequency !== kpi.frequency) {
        setFrequency(kpi.frequency);
        setDraft(valuesFor(kpi.targets, year, periods));
    }
    if (focusTarget && focusTarget.seq !== lastFocusSeq) {
        setLastFocusSeq(focusTarget.seq);
        if (year !== focusTarget.year) {
            setYear(focusTarget.year);
            setDraft(valuesFor(kpi.targets, focusTarget.year, periods));
        }
    }
    useEffect(() => {
        if (!focusTarget || !editable) {
            return;
        }
        const field = container.current?.querySelector<HTMLInputElement>(`input[name="target_${focusTarget.period}"]`);
        field?.focus();
    }, [focusTarget, editable]);
    const pick = (next: number) => {
        setYear(next);
        setDraft(valuesFor(kpi.targets, next, periods));
    };

    if (!editable) {
        return <TargetsRead kpi={kpi} periods={periods} />;
    }

    return (
        <div ref={container}>
            <Form
                action={`/kpis/${kpi.id}/targets`}
                method="put"
                className="@container grid gap-4 rounded-2xl bg-text/[0.03] p-4 ring-1 ring-text/[0.08]"
                options={{ preserveScroll: true, preserveState: true }}
                transform={(data) => targetItems(data, periods)}
            >
                {({ errors: failed, processing, recentlySuccessful }) => (
                    <>
                        <input type="hidden" name="year" value={year} />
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
                            <div className="flex items-center gap-2.5">
                                {/* The targets stay where they are once saved, so the save itself is said. */}
                                <span role="status" className="text-xs text-text-muted empty:hidden">
                                    {recentlySuccessful && common('saved')}
                                </span>
                                <Button
                                    type="submit"
                                    variant="secondary"
                                    size="sm"
                                    disabled={processing}
                                    className="h-8 rounded-full px-4 text-xs font-medium"
                                >
                                    {t('setYear')}
                                </Button>
                            </div>
                        </div>
                        <div
                            className={
                                periods.length === 1 ? 'grid max-w-48 gap-3' : 'grid grid-cols-2 gap-3 @sm:grid-cols-4'
                            }
                        >
                            {periods.map((period) => (
                                <Field key={period} label={labels.periodShort(period, kpi.frequency)}>
                                    {(control) => (
                                        <AmountInput
                                            {...control}
                                            name={`target_${period}`}
                                            unit={kpi.unit}
                                            className="w-full"
                                            value={draft[period - 1] ?? ''}
                                            onChange={(event) =>
                                                setDraft((values) =>
                                                    values.map((value, index) =>
                                                        index === period - 1 ? event.target.value : value,
                                                    ),
                                                )
                                            }
                                        />
                                    )}
                                </Field>
                            ))}
                        </div>
                        <p className="text-[0.6875rem] text-text-muted/75">
                            {t('targetsHint', { unit: labels.unit(kpi.unit).toLocaleLowerCase() })}
                        </p>
                        <div role="status" className="empty:hidden">
                            {Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
                        </div>
                    </>
                )}
            </Form>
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
