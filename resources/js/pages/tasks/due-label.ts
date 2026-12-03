import { useFormatter, useTranslations } from 'use-intl';

import type { Task } from './types';

export type DueLabel = { label: string; absolute: string; tone: 'danger' | 'accent' | 'muted' };

/** A calendar day as a moment at midnight UTC, the zone every day here is formatted in. */
export function atUtc(day: string): Date {
    return new Date(`${day}T00:00:00Z`);
}

export function addDays(day: string, days: number): string {
    const date = atUtc(day);

    date.setUTCDate(date.getUTCDate() + days);

    return date.toISOString().slice(0, 10);
}

// Ported from Enan's useDueLabel: lists show relative due wording and keep the absolute date for
// hover. Overdue counts days back, today and tomorrow are words, the rest of the week is a weekday,
// later is the date. The band comes from the server (TASKS-B03); only the wording is decided here.
export function useDueLabel(today: string) {
    const t = useTranslations('tasks');
    const format = useFormatter();

    return (task: Pick<Task, 'due_date' | 'band'>): DueLabel | null => {
        if (!task.due_date) {
            return null;
        }

        const due = atUtc(task.due_date);
        const absolute = format.dateTime(due, {
            day: 'numeric',
            month: 'short',
            year: 'numeric',
            timeZone: 'UTC',
            calendar: 'gregory',
        });

        if (task.band === 'today') {
            return { label: t('today'), absolute, tone: 'accent' };
        }

        if (task.band === 'overdue') {
            const label =
                task.due_date === addDays(today, -1)
                    ? t('yesterday')
                    : format.relativeTime(due, { now: atUtc(today), unit: 'day' });

            return { label, absolute, tone: 'danger' };
        }

        if (task.band === 'week' && task.due_date <= addDays(today, 6)) {
            const label =
                task.due_date === addDays(today, 1)
                    ? t('tomorrow')
                    : format.dateTime(due, { weekday: 'long', timeZone: 'UTC' });

            return { label, absolute, tone: 'muted' };
        }

        return { label: absolute, absolute, tone: 'muted' };
    };
}
