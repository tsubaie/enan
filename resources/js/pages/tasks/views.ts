import {
    AlertCircle,
    CalendarDays,
    CheckCircle2,
    Clock,
    Inbox,
    ListChecks,
    Moon,
    Play,
    Sun,
    Trash2,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Group, SortOption, View } from '@/entity/core/types';

import type { Task, TaskBand } from './types';

/** TASKS-B04, in the order the rail lists them. The featured ones are the strip's readings. */
export function useTaskViews(): View[] {
    const t = useTranslations('tasks');

    return [
        { id: 'all', label: t('all'), icon: ListChecks },
        { id: 'today', label: t('today'), icon: Sun, featured: 1, tone: 'accent' },
        { id: 'overdue', label: t('overdue'), icon: AlertCircle, featured: 2, tone: 'danger' },
        { id: 'upcoming', label: t('upcoming'), icon: CalendarDays },
        { id: 'next', label: t('next'), icon: Play, featured: 3 },
        { id: 'waiting', label: t('waiting'), icon: Clock, featured: 4 },
        { id: 'inbox', label: t('inbox'), icon: Inbox, featured: 0 },
        { id: 'someday', label: t('someday'), icon: Moon },
        { id: 'completed', label: t('completed'), icon: CheckCircle2, separated: true },
        { id: 'trash', label: t('trash'), icon: Trash2 },
    ];
}

/** TASKS-B07: the module's own order first, then the ones the reader can choose. */
export function useTaskSorts(): SortOption[] {
    const t = useTranslations('tasks');

    return [
        { id: '', label: t('default') },
        { id: 'due_date', label: t('due_date') },
        { id: 'priority', label: t('priority') },
        { id: 'title', label: t('title') },
        { id: 'created_at', label: t('created_at') },
        { id: 'updated_at', label: t('updated_at') },
    ];
}

const tones: Partial<Record<TaskBand, Group['tone']>> = { overdue: 'danger', today: 'accent' };

/** The band a task is listed under. Completed and deleted tasks have none, so their lists are flat. */
export function useTaskGroup(view: string): (task: Task) => Group | null {
    const t = useTranslations('tasks');

    return (task) =>
        task.band && view !== 'trash' ? { key: task.band, heading: t(task.band), tone: tones[task.band] } : null;
}
