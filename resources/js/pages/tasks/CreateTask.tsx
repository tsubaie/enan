import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';

import { DueDateField, PrioritySelect, StatusSelect } from './TaskPickers';
import type { NewTask, TaskPriority, TaskStatus } from './types';

// TASKS-B01: a task needs only a title; the rest can be set now or on the record. Ported from
// Enan's create form: the same fields in the same order as the record, on the same sheet. Each
// field is named for `NewTask`, and a picker carries its value in a hidden input.
export function CreateTask({ api, today }: { api: CreateApi; today: string }) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
    const [status, setStatus] = useState<TaskStatus>('inbox');
    const [priority, setPriority] = useState<TaskPriority | ''>('');
    const [dueDate, setDueDate] = useState<string | null>(null);

    return (
        <EntityCreateForm title={t('newTask')} action={api.action} cancel={api.cancel}>
            {(failed) => {
                const error = (field: keyof NewTask) => (failed[field] ? errors('validation_failed') : undefined);

                return (
                    <div className="grid min-w-0 gap-6">
                        <Field label={t('title')} error={error('title')}>
                            {(field) => <Input name="title" required={true} maxLength={500} {...field} />}
                        </Field>
                        {/* A picker only offers values the server takes, so a refusal here has no field to sit under. */}
                        {(error('status') ?? error('priority') ?? error('due_date')) && (
                            <ErrorPanel>{errors('validation_failed')}</ErrorPanel>
                        )}
                        <PropertySheet>
                            <Property label={t('status')}>
                                <StatusSelect name="status" value={status} onChange={setStatus} />
                            </Property>
                            <Property label={t('priority')} empty={!priority}>
                                <PrioritySelect name="priority" value={priority} onChange={setPriority} />
                            </Property>
                            <Property label={t('dueDate')} empty={!dueDate}>
                                <DueDateField name="due_date" value={dueDate} onChange={setDueDate} today={today} />
                            </Property>
                        </PropertySheet>
                        <Field label={t('description')} error={error('description')}>
                            {(field) => <Textarea name="description" rows={5} {...field} />}
                        </Field>
                    </div>
                );
            }}
        </EntityCreateForm>
    );
}
