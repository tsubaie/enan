import { Form } from '@inertiajs/react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';

import { AmountInput } from './KpiReadings';
import { useKpiLabels } from './labels';
import { periodOf, periodsPerYear } from './periods';
import type { KpiRecord, Target } from './types';

type Props = { kpi: KpiRecord; today: string; editable: boolean };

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
export function KpiTargets({ kpi, today, editable }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const labels = useKpiLabels();
    const periods = Array.from({ length: periodsPerYear(kpi.frequency) }, (_, index) => index + 1);
    const [year, setYear] = useState(periodOf(today, kpi.frequency).year);
    const [draft, setDraft] = useState(() => valuesFor(kpi.targets, year, periods));
    const pick = (next: number) => {
        setYear(next);
        setDraft(valuesFor(kpi.targets, next, periods));
    };

    if (!editable) {
        return <TargetsRead kpi={kpi} periods={periods} />;
    }

    return (
        <Form
            action={`/kpis/${kpi.id}/targets`}
            method="put"
            className="grid gap-3 px-2"
            options={{ preserveScroll: true, preserveState: true }}
            transform={(data) => targetItems(data, periods)}
        >
            {({ errors: failed, processing, recentlySuccessful }) => (
                <>
                    <input type="hidden" name="year" value={year} />
                    <div
                        role="group"
                        aria-label={t('year')}
                        className="inline-flex items-center gap-0.5 justify-self-start rounded-full border p-0.5"
                    >
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t('previousYear')}
                            className="size-7 rounded-full px-0 text-text-muted"
                            onClick={() => pick(year - 1)}
                        >
                            <ChevronLeft className="size-4 rtl:rotate-180" aria-hidden={true} />
                        </Button>
                        {/* The figure is what changes when an arrow is pressed, so it is what is announced. */}
                        <span role="status" className="min-w-14 text-center text-sm font-medium tabular-nums">
                            {labels.year(year)}
                        </span>
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t('nextYear')}
                            className="size-7 rounded-full px-0 text-text-muted"
                            onClick={() => pick(year + 1)}
                        >
                            <ChevronRight className="size-4 rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </div>
                    <div className="flex flex-wrap items-end gap-3">
                        {periods.map((period) => (
                            <Field key={period} label={labels.periodShort(period, kpi.frequency)}>
                                {(control) => (
                                    <AmountInput
                                        {...control}
                                        name={`target_${period}`}
                                        unit={kpi.unit}
                                        className="w-24"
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
                        <Button type="submit" variant="secondary" disabled={processing}>
                            {t('setYear')}
                        </Button>
                        {/* The targets stay where they are once saved, so the save itself is said. */}
                        <span role="status" className="self-center text-xs text-text-muted empty:hidden">
                            {recentlySuccessful && common('saved')}
                        </span>
                    </div>
                    <p className="text-xs text-text-muted">
                        {t('targetsHint', { unit: labels.unit(kpi.unit).toLocaleLowerCase() })}
                    </p>
                    <div role="status" className="empty:hidden">
                        {Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
                    </div>
                </>
            )}
        </Form>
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
        <div className="overflow-x-auto">
            <table className="w-full text-sm">
                <caption className="sr-only">{t('targetsCaption', { name: kpi.name })}</caption>
                <thead className="text-xs text-text-muted">
                    <tr>
                        <th scope="col" className="px-2 py-2 text-start font-normal">
                            {t('year')}
                        </th>
                        {periods.map((period) => (
                            <th key={period} scope="col" className="px-2 py-2 text-end font-normal">
                                {labels.periodShort(period, kpi.frequency)}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {years.map((row) => (
                        <tr key={row} className="border-t">
                            <th scope="row" className="px-2 py-2 text-start font-normal tabular-nums">
                                {labels.year(row)}
                            </th>
                            {periods.map((period) => {
                                const target = kpi.targets.find((item) => item.year === row && item.period === period);

                                return (
                                    <td key={period} className="px-2 py-2 text-end whitespace-nowrap tabular-nums">
                                        {target ? (
                                            labels.value(target.target_value, kpi.unit)
                                        ) : (
                                            <span className="text-text-muted">{t('unset')}</span>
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
