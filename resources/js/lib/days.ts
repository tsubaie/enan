// Ported from Enan's core/time/days: calendar-day arithmetic on `YYYY-MM-DD` strings. It runs at
// UTC midnight, where no zone can shift the date.
const DAY_MS = 86_400_000;

export function dayValue(day: string): number {
    const [year = 1970, month = 1, date = 1] = day.split('-').map(Number);

    return Date.UTC(year, month - 1, date);
}

export function dayOf(utcMs: number): string {
    return new Date(utcMs).toISOString().slice(0, 10);
}

/** A calendar day as a moment at midnight UTC, the zone every day here is formatted in. */
export function atUtc(day: string): Date {
    return new Date(dayValue(day));
}

export function addDays(day: string, days: number): string {
    return dayOf(dayValue(day) + days * DAY_MS);
}

/** ISO weekday: Monday 1 to Sunday 7. */
export function weekdayOf(day: string): number {
    const sunday = new Date(dayValue(day)).getUTCDay();

    return sunday === 0 ? 7 : sunday;
}
