import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/core/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';

import { DueDateField, PrioritySelect, StatusSelect } from './TaskPickers';
import type { NewTask, TaskPriority, TaskStatus } from './types';

// TASKS-B01: a task needs only a title; the rest can be set now or on the record. Ported from
// Enan's create form: the same fields in the same order as the record, on the same sheet.
export function CreateTask({ api, today }: { api: CreateApi<NewTask>; today: string }) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
    const [status, setStatus] = useState<TaskStatus>('inbox');
    const [priority, setPriority] = useState<TaskPriority | ''>('');
    const [dueDate, setDueDate] = useState<string | null>(null);
    const failed = (field: keyof NewTask) => (api.errors[field] ? errors('validation_failed') : undefined);

    function submit(form: FormData) {
        const text = (name: keyof NewTask) => {
            const value = form.get(name);

            return typeof value === 'string' ? value.trim() || null : null;
        };

        api.submit({
            title: text('title') ?? '',
            description: text('description'),
            status,
            priority: priority || null,
            due_date: dueDate,
        });
    }

    return (
        <EntityCreateForm title={t('newTask')} pending={api.pending} cancel={api.cancel} onSubmit={submit}>
            <div className="grid min-w-0 gap-6">
                <Field label={t('title')} error={failed('title')}>
                    {(field) => <Input name="title" required={true} maxLength={500} {...field} />}
                </Field>
                {/* A picker only offers values the server takes, so a refusal here has no field to sit under. */}
                {(failed('status') ?? failed('priority') ?? failed('due_date')) && (
                    <ErrorPanel>{errors('validation_failed')}</ErrorPanel>
                )}
                <PropertySheet>
                    <Property label={t('status')}>
                        <StatusSelect value={status} onChange={setStatus} />
                    </Property>
                    <Property label={t('priority')} empty={!priority}>
                        <PrioritySelect value={priority} onChange={setPriority} />
                    </Property>
                    <Property label={t('dueDate')} empty={!dueDate}>
                        <DueDateField value={dueDate} onChange={setDueDate} today={today} />
                    </Property>
                </PropertySheet>
                <Field label={t('description')} error={failed('description')}>
                    {(field) => <Textarea name="description" rows={5} {...field} />}
                </Field>
            </div>
        </EntityCreateForm>
    );
}
