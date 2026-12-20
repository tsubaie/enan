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

const HISTORY = 8;

/**
 * KPIS-B05: the periods a trend draws: back to the oldest reading or target, at most eight, and
 * forward to the last planned one, never past the end of this year. When `focus` names a period
 * outside that span (for example next year's Q1 from the record's toggle), the window slides to
 * include it while keeping its size.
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
    let last = Math.min(Math.max(now, ...marks), yearEnd);
    let from = Math.max(Math.min(now, ...marks), last - (HISTORY - 1));

    if (focus) {
        const target = periodIndex(focus, frequency);
        const count = last - from + 1;

        if (target > last) {
            last = target;
            from = count >= 4 ? last - count + 1 : Math.max(from, last - (HISTORY - 1));
        } else if (target < from) {
            from = target;
            last = count >= 4 ? from + count - 1 : Math.min(last, from + (HISTORY - 1));
        }
    }

    return Array.from({ length: last - from + 1 }, (_, index) => shiftPeriod(current, from + index - now, frequency));
}
