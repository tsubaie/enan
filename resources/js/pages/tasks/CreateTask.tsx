import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/core/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';

import { DueDateField, PrioritySelect } from './TaskPickers';
import type { NewTask, TaskPriority } from './types';

// TASKS-B01: a task needs only a title; the rest can be set now or on the record.
export function CreateTask({ api, today }: { api: CreateApi<NewTask>; today: string }) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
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
            priority: priority || null,
            due_date: dueDate,
        });
    }

    return (
        <EntityCreateForm title={t('newTask')} pending={api.pending} cancel={api.cancel} onSubmit={submit}>
            <Field label={t('title')} error={failed('title')}>
                {(field) => <Input name="title" required={true} maxLength={500} {...field} />}
            </Field>
            <Field label={t('priority')} error={failed('priority')}>
                {(field) => <PrioritySelect value={priority} onChange={setPriority} id={field.id} />}
            </Field>
            <Field label={t('dueDate')} error={failed('due_date')}>
                {(field) => <DueDateField value={dueDate} onChange={setDueDate} today={today} id={field.id} />}
            </Field>
            <Field label={t('description')} error={failed('description')}>
                {(field) => <Textarea name="description" rows={5} {...field} />}
            </Field>
        </EntityCreateForm>
    );
}
