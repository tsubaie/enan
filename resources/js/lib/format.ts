import { useState } from 'react';
import { useFormatter } from 'use-intl';

import { atUtc } from './days';

// Ported from Enan's ui/format: the few shapes dates and counts are written in, so every surface
// writes them the same way.

/** BCP 47 locale tag with the chosen numbering system (`latn` for 123, `arab` for ١٢٣). */
export function intlLocale(locale: string, numerals?: 'western' | 'arabic') {
    return numerals === 'arabic' ? `${locale}-u-nu-arab` : `${locale}-u-nu-latn`;
}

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

/** A moment in full, such as "Dec 3, 2026, 2:05 PM", in the reader's own time zone. */
export function useDateTime() {
    const format = useFormatter();

    return (at: string) =>
        format.dateTime(new Date(at), {
            dateStyle: 'medium',
            timeStyle: 'short',
            calendar: 'gregory',
            timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        });
}

/** How long ago a moment was, such as "3 hours ago", counted from when the page was drawn. */
export function useRelativeTime() {
    const format = useFormatter();
    const [now] = useState(() => new Date());

    return (at: string) => format.relativeTime(new Date(at), now);
}

/** AI spending, kept in millionths of a US dollar. */
export function formatMicros(micros: number): string {
    const dollars = micros / 1_000_000;
    if (dollars === 0) return '$0.00';
    if (dollars < 0.01) return `$${dollars.toFixed(4)}`;
    return `$${dollars.toFixed(2)}`;
}
