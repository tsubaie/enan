import { useFormatter, useTranslations } from 'use-intl';

import { addDays, atUtc } from '@/lib/days';

// Ported from Enan's note date wording: today, tomorrow and yesterday are words, the rest of the
// past week is a weekday, and anything else is the date.
export function useNoteDate(today: string) {
    const t = useTranslations('notes');
    const format = useFormatter();

    return (date: string): string => {
        if (date === today) {
            return t('today');
        }
        if (date === addDays(today, 1)) {
            return t('tomorrow');
        }
        if (date === addDays(today, -1)) {
            return t('yesterday');
        }
        if (date < today && date >= addDays(today, -6)) {
            return format.dateTime(atUtc(date), { weekday: 'long', timeZone: 'UTC' });
        }

        return format.dateTime(atUtc(date), {
            day: 'numeric',
            month: 'short',
            year: 'numeric',
            timeZone: 'UTC',
            calendar: 'gregory',
        });
    };
}
