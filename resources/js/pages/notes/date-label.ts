import { useFormatter, useLocale, useTranslations } from 'use-intl';

import { addDays, atUtc } from '@/lib/days';

// Days back that still read as "n days ago"; anything older is the date itself.
const RECENT_DAYS = 5;

// Today, tomorrow and yesterday are words, up to five days back is "n days ago", and anything else
// is the date.
export function useNoteDate(today: string) {
    const t = useTranslations('notes');
    const format = useFormatter();
    const ago = new Intl.RelativeTimeFormat(useLocale(), { numeric: 'always' });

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
        for (let days = 2; days <= RECENT_DAYS; days++) {
            if (date === addDays(today, -days)) {
                return ago.format(-days, 'day');
            }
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
