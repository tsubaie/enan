// The period arithmetic the record needs to lay out a trend and a year of targets. The statuses
// themselves are worked out by the server (src/support/kpis.rs), never here.
export type Frequency = 'monthly' | 'quarterly' | 'annual';

/** 1 to 12 monthly, 1 to 4 quarterly, 1 annually. */
export type Period = { year: number; period: number };

export const periodsPerYear = (frequency: Frequency) =>
    frequency === 'monthly' ? 12 : frequency === 'quarterly' ? 4 : 1;

/** The period a `YYYY-MM-DD` day falls in. */
export function periodOf(day: string, frequency: Frequency): Period {
    const months = 12 / periodsPerYear(frequency);

    return { year: Number(day.slice(0, 4)), period: Math.floor((Number(day.slice(5, 7)) - 1) / months) + 1 };
}

export const periodIndex = (period: Period, frequency: Frequency) =>
    period.year * periodsPerYear(frequency) + period.period - 1;

export function shiftPeriod(period: Period, by: number, frequency: Frequency): Period {
    const size = periodsPerYear(frequency);
    const index = periodIndex(period, frequency) + by;

    return { year: Math.floor(index / size), period: (((index % size) + size) % size) + 1 };
}

/** KPIS-B05: ten years of months; the server's `HISTORY_PERIODS` is the same. */
const TREND_PERIODS = 120;

/**
 * KPIS-B05: the periods a trend draws: every one from the oldest reading or target forward to the last
 * planned one, never past the end of this year and at most the latest `TREND_PERIODS`. When `focus` names a period outside that span (for
 * example next year's Q1 from the record's toggle), the span reaches it.
 */
export function trendSpan(
    today: string,
    frequency: Frequency,
    readingDays: string[],
    targets: Period[],
    focus?: Period,
): Period[] {
    const current = periodOf(today, frequency);
    const now = periodIndex(current, frequency);
    const yearEnd = periodIndex({ year: current.year, period: periodsPerYear(frequency) }, frequency);
    const marks = [
        ...readingDays.filter((day) => day <= today).map((day) => periodIndex(periodOf(day, frequency), frequency)),
        ...targets.map((target) => periodIndex(target, frequency)),
    ];
    const reached = focus ? [periodIndex(focus, frequency)] : [];
    const last = Math.max(Math.min(Math.max(now, ...marks), yearEnd), ...reached);
    const from = Math.max(Math.min(now, ...marks, ...reached), last - TREND_PERIODS + 1);

    return Array.from({ length: last - from + 1 }, (_, index) => shiftPeriod(current, from + index - now, frequency));
}
