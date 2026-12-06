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

import type { Facet, Group, SortOption, View } from '@/entity/core/types';

import { useCommitteeFacet } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { priorities, type Assignee, type Task, type TaskBand } from './types';

/** TASKS-B04, in the order the rail lists them. */
export function useTaskViews(): View[] {
    const t = useTranslations('tasks');

    return [
        { id: 'all', label: t('all'), icon: ListChecks },
        { id: 'today', label: t('today'), icon: Sun },
        { id: 'overdue', label: t('overdue'), icon: AlertCircle },
        { id: 'upcoming', label: t('upcoming'), icon: CalendarDays },
        { id: 'next', label: t('next'), icon: Play },
        { id: 'waiting', label: t('waiting'), icon: Clock },
        { id: 'inbox', label: t('inbox'), icon: Inbox },
        { id: 'someday', label: t('someday'), icon: Moon },
        { id: 'completed', label: t('completed'), icon: CheckCircle2, separated: true },
        { id: 'trash', label: t('trash'), icon: Trash2 },
    ];
}

/** TASKS-B05: the list narrows by priority, by owner, by committee and by one due day, on top of the view and the search. */
export function useTaskFacets(today: string, people: Assignee[], committees: CommitteeChoice[]): Facet[] {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const committee = useCommitteeFacet(committees);

    return [
        {
            key: 'priority',
            label: t('priority'),
            options: [
                { value: '', label: common('all') },
                ...priorities.map((priority) => ({ value: priority, label: t(priority) })),
            ],
        },
        {
            key: 'owner',
            label: t('owner'),
            options: [
                { value: '', label: common('all') },
                ...people.map((person) => ({ value: person.id, label: person.name })),
            ],
        },
        committee,
        // EP-B42: one day, picked the way every other date is picked.
        { key: 'due', kind: 'date', label: t('dueOn'), today },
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
