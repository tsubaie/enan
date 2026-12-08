import {
    AlarmClock,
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
    XCircle,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Facet, Group, SortOption, View } from '@/entity/core/types';

import { useCommitteeFacet } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { priorities, type Assignee, type Task, type TaskBand } from './types';

/** TASKS-B04, grouped by GTD workflow stage: Capture → Focus → Organize → Archive. */
export function useTaskViews(): View[] {
    const t = useTranslations('tasks');
    const capture = t('sectionCapture');
    const focus = t('sectionFocus');
    const organize = t('sectionOrganize');
    const archive = t('sectionArchive');

    return [
        { id: 'inbox', label: t('inbox'), icon: Inbox, section: capture },
        { id: 'today', label: t('today'), icon: Sun, section: focus },
        { id: 'overdue', label: t('overdue'), icon: AlertCircle, section: focus, tone: 'danger' },
        { id: 'upcoming', label: t('upcoming'), icon: CalendarDays, section: focus },
        { id: 'next', label: t('next'), icon: Play, section: organize },
        { id: 'waiting', label: t('waiting'), icon: Clock, section: organize },
        { id: 'someday', label: t('someday'), icon: Moon, section: organize },
        { id: 'all', label: t('all'), icon: ListChecks, section: organize },
        { id: 'snoozed', label: t('snoozed'), icon: AlarmClock, section: archive },
        { id: 'completed', label: t('completed'), icon: CheckCircle2, section: archive },
        { id: 'closed', label: t('closed'), icon: XCircle, section: archive },
        { id: 'trash', label: t('trash'), icon: Trash2, section: archive },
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
        task.band && view !== 'trash' && view !== 'snoozed' && view !== 'closed'
            ? { key: task.band, heading: t(task.band), tone: tones[task.band] }
            : null;
}
