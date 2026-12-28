import { DollarSign, Hash, Percent, SaudiRiyal, Star, type LucideIcon } from 'lucide-react';
import { useFormatter, useTranslations } from 'use-intl';

import type { Tone } from '@/components/Meter';
import { atUtc } from '@/lib/days';

import type { Frequency, Period } from './periods';
import type { Direction, Kpi, KpiStatus, Unit } from './types';

// Ported from Enan's use-kpi-labels: one vocabulary for the scorecard's states. Status never
// travels as colour alone: every place that paints a mark also prints the word.
const tones: Record<KpiStatus, Tone> = {
    on_target: 'positive',
    near_target: 'caution',
    off_target: 'negative',
    no_data: 'neutral',
    stale: 'neutral',
    no_target: 'neutral',
};

const inks: Record<Tone, string> = {
    positive: 'text-status-good-ink',
    caution: 'text-status-warn-ink',
    negative: 'text-status-bad-ink',
    neutral: 'text-text-muted',
};

const chips: Record<Tone, string> = {
    positive: 'bg-status-good/15 text-status-good-ink',
    caution: 'bg-status-warn/15 text-status-warn-ink',
    negative: 'bg-status-bad/15 text-status-bad-ink',
    neutral: 'bg-surface-raised text-text-muted',
};

export const unitIcons: Record<Unit, LucideIcon> = {
    count: Hash,
    percent: Percent,
    sar: SaudiRiyal,
    usd: DollarSign,
    points: Star,
};

const unitNames = {
    count: 'unitCount',
    percent: 'unitPercent',
    sar: 'unitSar',
    usd: 'unitUsd',
    points: 'unitPoints',
} as const;

const valueForms = {
    count: 'valueCount',
    percent: 'valuePercent',
    sar: 'valueSar',
    usd: 'valueUsd',
    points: 'valuePoints',
} as const;

export function useKpiLabels() {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const format = useFormatter();
    const decimal = (value: number) => format.number(value, { maximumFractionDigits: 2 });
    const compactNumber = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 2 });
    // A year is an identifier, not a quantity: no thousands separator.
    const year = (value: number) => format.number(value, { useGrouping: false, maximumFractionDigits: 0 });
    const month = (period: Period, withYear: boolean) =>
        format.dateTime(new Date(Date.UTC(period.year, period.period - 1, 1)), {
            calendar: 'gregory',
            month: 'short',
            year: withYear ? 'numeric' : undefined,
            timeZone: 'UTC',
        });
    // A unit belongs to its value, so the two are joined by the catalog rather than concatenated.
    const value = (amount: number, unit: Unit) => t(valueForms[unit], { value: decimal(amount) });
    // Compact form for chart labels (e.g. 5.35M, 16.8%); full unit stays in the hover summary and table.
    const compact = (amount: number, unit: Unit) => {
        const short = compactNumber.format(amount);

        return unit === 'percent' ? t(valueForms.percent, { value: short }) : short;
    };

    return {
        status: (status: KpiStatus) => t(status),
        tone: (status: KpiStatus) => tones[status],
        chip: (status: KpiStatus) => chips[tones[status]],
        unit: (unit: Unit) => t(unitNames[unit]),
        /** The unit's mark alone (%, SAR), for an entry field; a plain count has none. */
        symbol: (unit: Unit) => t(valueForms[unit], { value: '' }).trim(),
        value,
        compact,
        year,
        percent: (ratio: number) => format.number(ratio, { style: 'percent', maximumFractionDigits: 0 }),
        change: (ratio: number) =>
            format.number(ratio, { style: 'percent', maximumFractionDigits: 0, signDisplay: 'exceptZero' }),
        // A change is good or bad by the direction the KPI is meant to move, never by its sign.
        changeInk: (change: number, direction: Direction) =>
            change === 0 ? inks.neutral : change > 0 === (direction === 'higher') ? inks.positive : inks.negative,
        /** A signed amount in the unit; between two percentages it is percentage points, not a percent of either. */
        difference: (amount: number, unit: Unit) => {
            const signed = format.number(amount, { maximumFractionDigits: 2, signDisplay: 'exceptZero' });

            return unit === 'percent'
                ? t('percentagePoints', { value: signed })
                : t(valueForms[unit], { value: signed });
        },
        /** A period the way its cadence is spoken: a month by name, a quarter by number, a year alone. */
        period: (period: Period, frequency: Frequency) =>
            frequency === 'annual'
                ? year(period.year)
                : frequency === 'monthly'
                  ? month(period, true)
                  : t('quarterLabel', { quarter: period.period, year: year(period.year) }),
        /** The same period without its year, for a column header. */
        periodShort: (period: number, frequency: Frequency) =>
            frequency === 'annual'
                ? t('annual')
                : frequency === 'monthly'
                  ? month({ year: 2000, period }, false)
                  : t('quarterShort', { quarter: period }),
        // KPIS-B06: a deleted objective keeps its measures and is still named, as archived.
        objective: (kpi: Pick<Kpi, 'objective_name' | 'objective_deleted'>) =>
            kpi.objective_name
                ? kpi.objective_deleted
                    ? t('archivedObjective', { name: kpi.objective_name })
                    : kpi.objective_name
                : t('noObjective'),
        /** How long ago a calendar day was, in words. */
        // The formatter counts today as "in 0 days", so today is named.
        ago: (day: string, today: string) =>
            day === today
                ? common('today').toLocaleLowerCase()
                : format.relativeTime(atUtc(day), { now: atUtc(today), unit: 'day' }),
    };
}
