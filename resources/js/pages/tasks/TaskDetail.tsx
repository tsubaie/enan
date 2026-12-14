import { Link } from '@inertiajs/react';
import { CalendarDays, CircleDashed, Flag, Landmark, NotebookPen, RotateCcw, UserRound, XCircle } from 'lucide-react';
import { useId } from 'react';
import { useTranslations } from 'use-intl';

import { MenuItem } from '@/components/Menu';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { useComments } from '@/entity/adapter/useComments';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import type { Mentionable } from '@/components/markdown/mentions';
import { cn } from '@/lib/cn';
import { CommitteeSelect } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { Subtasks } from './Subtasks';
import { DueDateField, OwnerSelect, PrioritySelect, StatusSelect, TaskProperty } from './TaskPickers';
import { TaskSnoozeBanner } from './TaskSnooze';
import { TaskToggle } from './TaskToggle';
import { isReadOnly, type Assignee, type TaskPatch, type TaskRecord } from './types';

type Props = {
    task: TaskRecord;
    today: string;
    /** TASKS-B10: the people the task can be given to. */
    people: Assignee[];
    committees: CommitteeChoice[];
    api: RecordApi<TaskPatch>;
    /** The signed-in member's name. */ me?: string | undefined;
    /** EP-B54: everyone a comment can mention. */
    mentionable?: Mentionable[] | undefined;
};

// The record reads as a record (EP-B25): the title is its heading and the place it is edited, the
// properties are facts that become controls on contact, and each change saves on its own.
export function TaskDetail({ task, today, people, committees, api, me, mentionable }: Props) {
    const fields = useId();
    const returnTo = useReturnTo(task.title);
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const comments = useComments('task', task.id, 'tasks');
    const deleted = task.deleted_at !== null;
    const completed = task.status === 'completed';
    const closed = task.status === 'closed';
    const locked = isReadOnly(task) || task.can_edit === false;

    if (task.subtask_only) {
        return (
            <div className="grid min-w-0 gap-7">
                <div className="record-hero min-w-0">
                    <h2 tabIndex={-1} dir="auto" className={cn(recordTitle, 'plaintext px-2 outline-none')}>
                        {task.title}
                    </h2>
                </div>
                <Subtasks task={task} today={today} people={people} />
            </div>
        );
    }

    return (
        <div className="grid min-w-0 gap-7">
            {completed && !deleted && <p className="-mb-3 px-2 text-xs text-text-muted">{t('completedHint')}</p>}
            {closed && !deleted && <p className="-mb-3 px-2 text-xs text-text-muted">{t('closedHint')}</p>}
            <TaskSnoozeBanner task={task} api={api} />
            <div className="@container grid min-w-0 gap-4">
                <div className="record-hero flex min-w-0 flex-col items-start gap-3 @min-[29rem]:flex-row @min-[29rem]:items-center">
                    <div className="min-w-0 w-full @min-[29rem]:flex-1">
                        {locked ? (
                            <h2
                                tabIndex={-1}
                                dir="auto"
                                className={cn(
                                    recordTitle,
                                    'plaintext px-2 outline-none',
                                    completed && 'text-success line-through',
                                )}
                            >
                                {task.title}
                            </h2>
                        ) : (
                            <RecordTitleField
                                value={task.title}
                                label={t('title')}
                                required={common('titleRequired')}
                                save={(title) => api.save({ title })}
                            />
                        )}
                    </div>
                    {!deleted && !closed && <TaskToggle task={task} panel={api} />}
                </div>
                {/* TASKS-B22: where the task came from, and the way back to it. */}
                {task.source_note && (
                    <Link
                        href={returnTo(
                            `/notes?${task.source_note.deleted ? 'view=trash&' : ''}panel=${task.source_note.id}`,
                        )}
                        className="-mt-2 inline-flex max-w-full items-center gap-1.5 justify-self-start rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <NotebookPen aria-hidden={true} className="size-3.5 shrink-0" />
                        <span className="shrink-0">{t('sourceNote')}</span>
                        <bdi className="truncate">
                            {task.source_note.deleted ? t('noteTrashed') : task.source_note.title}
                        </bdi>
                    </Link>
                )}
                <fieldset
                    disabled={locked}
                    aria-label={t('taskDetails')}
                    data-autosave={true}
                    className="grid min-w-0 gap-3"
                >
                    <div className="-mt-2 min-w-0 text-text-muted [&_textarea]:text-base [&_textarea]:leading-relaxed">
                        <RecordTextField
                            value={task.description ?? ''}
                            label={t('description')}
                            placeholder={t('descriptionPlaceholder')}
                            save={(description) => api.save({ description })}
                        />
                    </div>
                    <div className="task-fields grid min-w-0 gap-0.5 border-y border-border/70 py-2">
                        <TaskProperty icon={UserRound} label={t('owner')} id={fields + '-owner'}>
                            <OwnerSelect
                                id={fields + '-owner'}
                                value={task.owner?.id ?? ''}
                                owner={task.owner}
                                people={people}
                                onChange={(owner) => api.save({ owner_id: owner || null })}
                            />
                        </TaskProperty>
                        <TaskProperty icon={CalendarDays} label={t('dueDate')} id={fields + '-dueDate'}>
                            <DueDateField
                                id={fields + '-dueDate'}
                                value={task.due_date}
                                today={today}
                                onChange={(due_date) => api.save({ due_date })}
                            />
                        </TaskProperty>
                        <TaskProperty
                            icon={CircleDashed}
                            label={t('status')}
                            id={fields + '-status'}
                            tone={completed ? 'completed' : 'status'}
                        >
                            <StatusSelect
                                id={fields + '-status'}
                                value={task.status}
                                onChange={(status) => status !== 'completed' && api.save({ status })}
                            />
                        </TaskProperty>
                        <TaskProperty
                            icon={Flag}
                            label={t('priority')}
                            id={fields + '-priority'}
                            tone={task.priority === 'urgent' ? 'urgent' : task.priority === 'high' ? 'high' : undefined}
                        >
                            <PrioritySelect
                                id={fields + '-priority'}
                                value={task.priority ?? ''}
                                onChange={(priority) => api.save({ priority: priority || null })}
                            />
                        </TaskProperty>
                        <TaskProperty icon={Landmark} label={t('committeeColumn')} id={fields + '-committeeColumn'}>
                            <CommitteeSelect
                                id={fields + '-committeeColumn'}
                                value={task.committee?.id ?? ''}
                                current={task.committee}
                                committees={committees}
                                onChange={(committee) => api.save({ committee_id: committee || null })}
                            />
                        </TaskProperty>
                    </div>
                </fieldset>
            </div>
            <Subtasks task={task} today={today} people={people} />
            <EntityComments
                comments={task.comments}
                canComment={task.can_comment}
                maxPinned={task.max_pinned_comments}
                me={me}
                people={mentionable}
                {...comments}
            />
        </div>
    );
}

/** Record menu action between Copy link and Move to trash: close an open task or reopen a closed one. */
export function TaskCloseItem({ task, api }: { task: TaskRecord; api: RecordApi<TaskPatch> }) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const act = useAction('tasks');
    const offerUndo = useUndoToast();
    const notice = useNotice();

    if (task.deleted_at !== null || task.status === 'completed' || task.can_edit === false || task.subtask_only) {
        return null;
    }

    const closed = task.status === 'closed';
    const Icon = closed ? RotateCcw : XCircle;

    function run() {
        api.settled(() => {
            void (async () => {
                const revision = api.revision();

                try {
                    await act(closed ? 'delete' : 'post', `/tasks/${task.id}/closure`, { revision });

                    if (closed) {
                        notice(t('reopenedToast'));
                    } else {
                        api.close();
                        offerUndo({
                            message: t('closedToast'),
                            labels: { undo: common('undo'), failed: t('undoCloseFailed') },
                            undo: () => act('delete', `/tasks/${task.id}/closure`, { revision: revision + 1 }),
                        });
                    }
                } catch (error) {
                    const fields = error instanceof SaveError ? error.fields : {};
                    notice(fields.revision ? errors('conflict') : common('error'));
                }
            })();
        });
    }

    return (
        <MenuItem onClick={run}>
            <Icon aria-hidden={true} />
            {t(closed ? 'reopenTask' : 'closeTask')}
        </MenuItem>
    );
}
