import { useTranslations } from 'use-intl';

import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { useNotice } from '@/components/Toast';
import { useAction } from '@/entity/adapter/useAction';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { Subtasks } from './Subtasks';
import { DueDateField, PrioritySelect, StatusSelect } from './TaskPickers';
import { TaskToggle } from './TaskToggle';
import type { TaskPatch, TaskRecord } from './types';

type Props = {
    task: TaskRecord;
    today: string;
    api: RecordApi<TaskPatch>;
    /** The signed-in member's name. */ me?: string | undefined;
};

// The record reads as a record (EP-B25): the title is its heading and the place it is edited, the
// properties are facts that become controls on contact, and each change saves on its own.
export function TaskDetail({ task, today, api, me }: Props) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const act = useAction('tasks');
    const notice = useNotice();
    const deleted = task.deleted_at !== null;
    // A write to a comment that fails is said once, here; the part that asked keeps its state.
    const told = (write: Promise<void>) =>
        write.catch((error: unknown) => {
            notice(common('error'));
            throw error;
        });
    const completed = task.status === 'completed';
    // A task in the trash or already completed is read, not edited.
    const locked = deleted || completed;

    return (
        <div className="grid min-w-0 gap-7">
            {completed && !deleted && <p className="-mb-3 px-2 text-xs text-text-muted">{t('completedHint')}</p>}
            <div className="record-hero flex min-w-0 items-start gap-3">
                {/* Beside the fields, not among them: a completed task's toggle is the way back to editing it. */}
                {!deleted && (
                    <div className="flex h-9 shrink-0 items-center ps-2">
                        <TaskToggle task={task} onCompleted={api.close} />
                    </div>
                )}
                <div className="min-w-0 flex-1">
                    {locked ? (
                        <h2
                            tabIndex={-1}
                            dir="auto"
                            className={cn(
                                recordTitle,
                                'plaintext px-2 outline-none',
                                completed && 'text-text-muted line-through',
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
            </div>
            <fieldset disabled={locked} data-autosave={true} className="grid min-w-0 gap-7">
                <PropertySheet layout="strip">
                    <Property label={t('status')} quiet={true}>
                        <StatusSelect
                            value={task.status}
                            onChange={(status) => status !== 'completed' && api.save({ status })}
                        />
                    </Property>
                    <Property label={t('priority')} quiet={true} empty={!task.priority}>
                        <PrioritySelect
                            value={task.priority ?? ''}
                            onChange={(priority) => api.save({ priority: priority || null })}
                        />
                    </Property>
                    <Property label={t('dueDate')} quiet={true} empty={!task.due_date}>
                        <DueDateField
                            value={task.due_date}
                            today={today}
                            onChange={(due_date) => api.save({ due_date })}
                        />
                    </Property>
                </PropertySheet>
                <RecordSection title={t('description')} ruled={true}>
                    <RecordTextField
                        value={task.description ?? ''}
                        label={t('description')}
                        placeholder={t('descriptionPlaceholder')}
                        save={(description) => api.save({ description })}
                    />
                </RecordSection>
            </fieldset>
            <Subtasks task={task} />
            <EntityComments
                comments={task.comments}
                canComment={task.can_comment}
                maxPinned={task.max_pinned_comments}
                me={me}
                submit={(body) => told(act('post', `/tasks/${task.id}/comments`, { body }))}
                like={(comment, on) =>
                    told(act(on ? 'post' : 'delete', `/tasks/${task.id}/comments/${comment.id}/like`))
                }
                pin={(comment, on) => told(act(on ? 'post' : 'delete', `/tasks/${task.id}/comments/${comment.id}/pin`))}
            />
        </div>
    );
}
