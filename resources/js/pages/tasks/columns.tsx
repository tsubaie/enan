import { Avatar } from '@/components/Avatar';
import { useTranslations } from 'use-intl';

import type { Column } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { CommitteeChip } from '@/pages/committees/CommitteePicker';

import { useDueLabel } from './due-label';
import type { Task } from './types';

// Ported from Enan's TaskColumns (EP-B29): the same facts the card carries, in columns. A card
// reads them as one sentence about a task; a table reads each down its own column.
export function useTaskColumns(today: string): Column<Task>[] {
    const t = useTranslations('tasks');
    const due = useDueLabel(today);

    return [
        {
            key: 'title',
            head: t('title'),
            primary: true,
            sort: 'title',
            cell: (task) => (
                <bdi
                    className={cn(
                        'line-clamp-2 font-medium',
                        task.status === 'completed' && 'text-text-muted line-through',
                    )}
                >
                    {task.title}
                </bdi>
            ),
        },
        { key: 'status', head: t('status'), cell: (task) => t(task.status) },
        {
            key: 'priority',
            head: t('priority'),
            sort: 'priority',
            cell: (task) => task.priority && t(task.priority),
        },
        {
            key: 'owner',
            head: t('owner'),
            cell: (task) =>
                task.owner && (
                    <span className="flex min-w-0 items-center gap-2">
                        <Avatar
                            name={task.owner.full_name}
                            hue={task.owner.color_hue}
                            letters={task.owner.initials}
                            size="xs"
                        />
                        <bdi className="truncate">{task.owner.name}</bdi>
                    </span>
                ),
        },
        {
            key: 'committee',
            head: t('committeeColumn'),
            cell: (task) => task.committee && <CommitteeChip committee={task.committee} />,
        },
        {
            key: 'due',
            head: t('dueDate'),
            numeric: true,
            sort: 'due_date',
            cell: (task) => {
                const label = due(task);

                return (
                    label &&
                    task.due_date && (
                        <time
                            dateTime={task.due_date}
                            title={label.absolute}
                            className={cn(
                                'whitespace-nowrap',
                                label.tone === 'danger' && 'font-medium text-danger',
                                label.tone === 'accent' && 'font-medium text-accent',
                            )}
                        >
                            {label.label}
                        </time>
                    )
                );
            },
        },
    ];
}
