import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Property, PropertySheet } from '@/components/Property';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { Textarea } from '@/components/Textarea';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { Subtasks } from './Subtasks';
import { DueDateField, PrioritySelect, StatusSelect } from './TaskPickers';
import { TaskToggle } from './TaskToggle';
import type { TaskPatch, TaskRecord } from './types';

type Props = { task: TaskRecord; today: string; api: RecordApi<TaskPatch> };

// The record reads as a record (EP-B25): the title is its heading and the place it is edited, the
// properties are facts that become controls on contact, and each change saves on its own.
export function TaskDetail({ task, today, api }: Props) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const deleted = task.deleted_at !== null;
    const completed = task.status === 'completed';
    // A task in the trash or already completed is read, not edited.
    const locked = deleted || completed;

    return (
        <div className="grid min-w-0 gap-6">
            {completed && !deleted && <p className="-mb-3 px-2 text-xs text-text-muted">{t('completedHint')}</p>}
            <div className="flex min-w-0 items-start gap-3">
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
            <fieldset disabled={locked} data-autosave={true} className="grid min-w-0 gap-6">
                <PropertySheet>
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
                <Description
                    value={task.description ?? ''}
                    label={t('description')}
                    save={(description) => api.save({ description })}
                />
            </fieldset>
            <Subtasks task={task} />
        </div>
    );
}

type DescriptionProps = { value: string; label: string; save: (value: string | null) => void };

// Saves on leave. The draft is re-based whenever the saved text changes, as the title's is.
function Description({ value, label, save }: DescriptionProps) {
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    return (
        <Textarea
            rows={4}
            maxLength={50000}
            aria-label={label}
            placeholder={label}
            value={draft}
            className="plaintext leading-relaxed"
            onChange={(event) => setDraft(event.target.value)}
            onBlur={(event) => {
                const next = event.target.value.trim();

                if (next !== value) {
                    save(next || null);
                }
            }}
        />
    );
}
