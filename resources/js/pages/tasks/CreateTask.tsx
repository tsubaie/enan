import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { ErrorPanel } from '@/components/ErrorPanel';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { recordField, recordTitle } from '@/components/RecordTitleField';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { CommitteeSelect, takesWork } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { DueDateField, OwnerSelect, PrioritySelect, StatusSelect } from './TaskPickers';
import type { Assignee, NewTask, TaskPriority, TaskStatus } from './types';

// TASKS-B01: a task needs only a title; the rest can be set now or on the record. The form is the
// record before it exists: the same title, facts strip and description, in the same places. Each
// field is named for `NewTask`, and a picker carries its value in a hidden input.
type Props = {
    api: CreateApi;
    today: string;
    people: Assignee[];
    committees: CommitteeChoice[];
    /** The committee the task starts in, when it is started from one. */
    committee?: string;
};

export function CreateTask({ api, today, people, committees, committee: initial = '' }: Props) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
    const [status, setStatus] = useState<TaskStatus>('inbox');
    const [priority, setPriority] = useState<TaskPriority | ''>('');
    const [dueDate, setDueDate] = useState<string | null>(null);
    const [owner, setOwner] = useState('');
    // A committee that takes no new work is not offered, so it is not kept either.
    const [committee, setCommittee] = useState(
        committees.some((item) => item.id === initial && takesWork(item)) ? initial : '',
    );

    return (
        <EntityCreateForm title={t('newTask')} action={api.action} cancel={api.cancel}>
            {(failed) => {
                const error = (field: keyof NewTask) => (failed[field] ? errors('validation_failed') : undefined);

                return (
                    <div className="grid min-w-0 gap-7">
                        <div className="grid gap-1">
                            <Input
                                name="title"
                                required={true}
                                maxLength={500}
                                aria-label={t('title')}
                                aria-invalid={error('title') ? true : undefined}
                                placeholder={t('title')}
                                className={cn(recordField, 'h-auto px-2 py-1', recordTitle)}
                            />
                            {error('title') && (
                                <span role="alert" className="px-2 text-xs text-danger">
                                    {error('title')}
                                </span>
                            )}
                        </div>
                        {/* A picker only offers values the server takes, so a refusal here has no field to sit under. */}
                        {(error('status') ??
                            error('priority') ??
                            error('due_date') ??
                            error('owner_id') ??
                            error('committee_id')) && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
                        <PropertySheet>
                            <Property label={t('status')} quiet={true}>
                                <StatusSelect name="status" value={status} onChange={setStatus} />
                            </Property>
                            <Property label={t('priority')} quiet={true} empty={!priority}>
                                <PrioritySelect name="priority" value={priority} onChange={setPriority} />
                            </Property>
                            <Property label={t('dueDate')} quiet={true} empty={!dueDate}>
                                <DueDateField name="due_date" value={dueDate} onChange={setDueDate} today={today} />
                            </Property>
                            <Property label={t('owner')} quiet={true} empty={!owner}>
                                <OwnerSelect name="owner_id" value={owner} onChange={setOwner} people={people} />
                            </Property>
                            <Property label={t('committeeColumn')} quiet={true} empty={!committee}>
                                <CommitteeSelect
                                    name="committee_id"
                                    value={committee}
                                    committees={committees}
                                    onChange={setCommittee}
                                />
                            </Property>
                            <Property label={t('description')} quiet={true}>
                                <div className="grid min-w-0 gap-1">
                                    <Textarea
                                        name="description"
                                        rows={2}
                                        maxLength={50000}
                                        aria-label={t('description')}
                                        aria-invalid={error('description') ? true : undefined}
                                        placeholder={t('descriptionPlaceholder')}
                                        className={cn(recordField, 'min-h-8 resize-none leading-relaxed')}
                                    />
                                    {error('description') && (
                                        <span role="alert" className="px-2 text-xs text-danger">
                                            {error('description')}
                                        </span>
                                    )}
                                </div>
                            </Property>
                        </PropertySheet>
                    </div>
                );
            }}
        </EntityCreateForm>
    );
}
