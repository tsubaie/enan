import type { Mentionable } from '@/components/markdown/mentions';
import { CalendarDays, CircleCheck, Flag, ListTodo, UserRound } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import type { AppliedFilters } from '@/entity/adapter/useListState';
import { AppShell } from '@/layouts/AppShell';
import type { SharedProps } from '@/types/shared';

import { useTaskColumns } from './columns';
import { CreateTask } from './CreateTask';
import { useGroupAction } from './GroupTasks';
import { TaskCloseItem, TaskDetail } from './TaskDetail';
import { TaskRow } from './TaskRow';
import { TaskSnoozeButton } from './TaskSnooze';
import { TaskToggle } from './TaskToggle';
import type { CommitteeChoice } from '@/pages/committees/types';

import { isReadOnly, type Assignee, type Task, type TaskPatch, type TaskRecord } from './types';
import { useTaskFacets, useTaskGroup, useTaskSorts, useTaskViews } from './views';

type Props = {
    tasks: { data: Task[]; per_page: number };
    /** How many top-level tasks each view holds under the current search (TASKS-B16). */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: TaskRecord | null;
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
    /** TASKS-B10: the people a task can be given to. */
    assignees: Assignee[];
    /** EP-B54: everyone a comment can mention (deferred after first paint). */
    mentionable?: Mentionable[] | undefined;
    /** The active committees, and the one the list is narrowed to. */
    committees: CommitteeChoice[];
} & Pick<SharedProps, 'user'>;

export default function Index({
    tasks,
    counts,
    filters,
    detail,
    today,
    assignees,
    mentionable,
    committees,
    user,
}: Props) {
    const t = useTranslations();
    const views = useTaskViews();
    const sorts = useTaskSorts();
    const group = useTaskGroup(filters.view);
    const columns = useTaskColumns(today);
    const facets = useTaskFacets(today, assignees, committees);
    const groupTasks = useGroupAction();

    return (
        <EntityPage<Task, TaskRecord, TaskPatch>
            module="tasks"
            empty={{
                icon: ListTodo,
                around: [CalendarDays, UserRound, Flag, CircleCheck],
                title: t('tasks.emptyTitle'),
                description: t('tasks.emptyDescription'),
                action: t('tasks.newTask'),
            }}
            title={t('common.tasks')}
            listProp="tasks"
            items={tasks.data}
            detail={detail}
            views={views}
            counts={counts}
            filters={filters}
            sorts={sorts}
            facets={facets}
            searchLabel={t('tasks.searchList')}
            group={group}
            storeUrl="/tasks"
            deletedMessage={t('tasks.deletedToast')}
            name={(task) => task.title}
            row={(task) => <TaskRow task={task} today={today} />}
            columns={columns}
            pageSize={tasks.per_page}
            // A task in the trash or closed is restored/reopened, not completed.
            rowAction={
                filters.view === 'trash' || filters.view === 'closed' ? undefined : (task) => <TaskToggle task={task} />
            }
            // What is already in the trash has nowhere further to go.
            bulkRemove={
                filters.view === 'trash' ? undefined : { url: '/tasks/deletions', message: t('tasks.deletedManyToast') }
            }
            // TASKS-B09: what is in the trash, completed, closed or snoozed is not gathered under a new parent.
            bulkActions={
                filters.view === 'trash' ||
                filters.view === 'completed' ||
                filters.view === 'closed' ||
                filters.view === 'snoozed'
                    ? []
                    : [groupTasks]
            }
            readOnly={isReadOnly}
            record={(task, api) => (
                <TaskDetail
                    task={task}
                    today={today}
                    people={assignees}
                    committees={committees}
                    api={api}
                    me={user?.name}
                    mentionable={mentionable}
                />
            )}
            recordActions={(task, api) => <TaskSnoozeButton task={task} today={today} api={api} />}
            recordMenu={(task, api) => <TaskCloseItem task={task} api={api} />}
            createForm={(api) => (
                <CreateTask
                    api={api}
                    today={today}
                    people={assignees}
                    committees={committees}
                    // COMM-B03: a task started from a committee, or from the list narrowed to one, starts in it.
                    committee={filters.committee ?? ''}
                />
            )}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
