import { useFormatter } from 'use-intl';

import { atUtc } from './days';

// Ported from Enan's ui/format: the few shapes dates and counts are written in, so every surface
// writes them the same way.

/** A calendar day, such as "Dec 3, 2026". */
export function usePlainDate() {
    const format = useFormatter();

    return (day: string) =>
        format.dateTime(atUtc(day), {
            day: 'numeric',
            month: 'short',
            year: 'numeric',
            calendar: 'gregory',
            timeZone: 'UTC',
        });
}

export function useCount() {
    const format = useFormatter();

    return (value: number) => format.number(value, { maximumFractionDigits: 0 });
}
