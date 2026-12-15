import { Form, Link } from '@inertiajs/react';
import { Flag, Plus } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { checklist, duePill } from '@/pages/tasks/checklist';
import { Avatar } from '@/components/Avatar';
import { Input } from '@/components/Input';
import { markListStale, recordFormOptions } from '@/entity/adapter/stale-list';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import { cn } from '@/lib/cn';

import { useDueLabel } from './due-label';
import { TaskToggle } from './TaskToggle';
import type { Task, TaskPriority } from './types';

export type LinkedTask = Pick<Task, 'id' | 'revision' | 'title' | 'status'> &
    Partial<Pick<Task, 'priority' | 'due_date' | 'band' | 'owner'>>;

type Props = {
    tasks: LinkedTask[];
    /** EP-B57: the name of the record that holds the list, which each task's panel offers to go back to. */
    from: string;
    /** Today's ISO date for relative due pills; omit when tasks carry no due dates. */
    today?: string;
    /** Creates a task inline by title alone; omit when the parent record is read-only. */
    add?: { action: string; list: 'notes' | 'committees' };
    addLabel: string;
    addPlaceholder: string;
    /** Optional trailing control per row (such as Note's detach button). */
    rowAction?: (task: LinkedTask) => ReactNode;
    /** Optional trailing control on the inline add row (such as Note's attach menu). */
    addAside?: ReactNode;
    emptyText?: string;
};

const priorityTone: Record<TaskPriority, string> = {
    urgent: 'text-danger',
    high: 'text-warning',
    medium: 'text-accent',
    low: 'text-text-muted',
};

// Shared task-list sheet for entities that hold related tasks (Committees, Notes, etc.):
// compact single-line rows matching Subtasks, with a unified inline `+ Add task` row at the foot.
export function LinkedTasks({
    tasks,
    from,
    today,
    add,
    addLabel,
    addPlaceholder,
    rowAction,
    addAside,
    emptyText,
}: Props) {
    const common = useTranslations('common');
    const [title, setTitle] = useState('');
    const returnTo = useReturnTo(from);
    const dueLabel = useDueLabel(today ?? '');

    if (tasks.length === 0 && !add) {
        return emptyText ? <p className="px-2 text-sm text-text-muted">{emptyText}</p> : null;
    }

    return (
        <div className={checklist.surface}>
            {tasks.length > 0 && (
                <ul className={checklist.lines}>
                    {tasks.map((task) => {
                        const due =
                            today && task.due_date
                                ? dueLabel({ due_date: task.due_date, band: task.band ?? 'nodate' })
                                : null;

                        return (
                            <li key={task.id} className={cn(checklist.row, 'group/linked')}>
                                <span className="flex w-11 shrink-0 justify-center">
                                    <TaskToggle task={task} />
                                </span>
                                <Link
                                    href={returnTo(`/tasks?view=all&panel=${task.id}`)}
                                    className="min-w-0 flex-1 truncate rounded-md px-2 py-1 font-normal outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                                >
                                    <bdi className={cn(task.status === 'completed' && 'text-success line-through')}>
                                        {task.title}
                                    </bdi>
                                </Link>
                                <span className="flex shrink-0 items-center gap-1.5 pe-1">
                                    {task.priority && (
                                        <Flag
                                            aria-hidden={true}
                                            className={cn('size-3.5 shrink-0', priorityTone[task.priority])}
                                        />
                                    )}
                                    {due && (
                                        <span title={due.absolute} className={cn(checklist.due, duePill[due.tone])}>
                                            {due.label}
                                        </span>
                                    )}
                                    {task.owner && (
                                        <span title={task.owner.name} className="shrink-0">
                                            <Avatar
                                                name={task.owner.full_name}
                                                hue={task.owner.color_hue}
                                                letters={task.owner.initials}
                                                size="xs"
                                            />
                                            <span className="sr-only">{task.owner.name}</span>
                                        </span>
                                    )}
                                </span>
                                {rowAction?.(task)}
                            </li>
                        );
                    })}
                </ul>
            )}
            {add && (
                <Form
                    action={add.action}
                    method="post"
                    className={checklist.add}
                    options={recordFormOptions(add.list)}
                    transform={(fields) => ({ title: String(fields.title).trim() })}
                    onBefore={() => Boolean(title.trim())}
                    onSuccess={() => {
                        markListStale();
                        setTitle('');
                    }}
                >
                    {({ errors, processing }) => (
                        <>
                            <span aria-hidden={true} className="flex w-11 shrink-0 justify-center text-text-muted/65">
                                <Plus className="size-4" />
                            </span>
                            <Input
                                name="title"
                                readOnly={processing}
                                value={title}
                                maxLength={500}
                                enterKeyHint="enter"
                                aria-label={addLabel}
                                placeholder={addPlaceholder}
                                className={checklist.input}
                                onChange={(event) => setTitle(event.target.value)}
                            />
                            {addAside}
                            {Object.keys(errors).length > 0 && (
                                <span role="alert" className="text-xs text-danger">
                                    {common('error')}
                                </span>
                            )}
                        </>
                    )}
                </Form>
            )}
        </div>
    );
}
