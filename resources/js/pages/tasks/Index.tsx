import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import { AppShell } from '@/layouts/AppShell';

import { CreateTask } from './CreateTask';
import { TaskDetail } from './TaskDetail';
import { TaskRow } from './TaskRow';
import type { NewTask, Task, TaskRecord } from './types';

type Props = {
    tasks: { data: Task[] };
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: TaskRecord | null;
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
};

export default function Index({ tasks, detail, today }: Props) {
    const t = useTranslations('common');

    return (
        <EntityPage<Task, TaskRecord, NewTask>
            title={t('tasks')}
            listProp="tasks"
            items={tasks.data}
            detail={detail}
            storeUrl="/tasks"
            name={(task) => task.title}
            row={(task) => <TaskRow task={task} today={today} />}
            record={(task) => <TaskDetail task={task} today={today} />}
            createForm={(api) => <CreateTask api={api} today={today} />}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
