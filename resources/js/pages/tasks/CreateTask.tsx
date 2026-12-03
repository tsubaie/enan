import { useTranslations } from 'use-intl';

import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { EntityCreateForm } from '@/entity/core/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';

import { priorities, type NewTask, type TaskPriority } from './types';

const control =
    'w-full min-w-0 rounded-lg border border-input bg-transparent px-2.5 py-1.5 text-base outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 md:text-sm dark:bg-input/30';

// TASKS-B01: a task needs only a title; the rest can be set now or on the record.
export function CreateTask({ api }: { api: CreateApi<NewTask> }) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
    const failed = (field: keyof NewTask) => (api.errors[field] ? errors('validation_failed') : undefined);

    function submit(form: FormData) {
        const text = (name: keyof NewTask) => {
            const value = form.get(name);

            return typeof value === 'string' ? value.trim() || null : null;
        };

        api.submit({
            title: text('title') ?? '',
            description: text('description'),
            priority: text('priority') as TaskPriority | null,
            due_date: text('due_date'),
        });
    }

    return (
        <EntityCreateForm title={t('newTask')} pending={api.pending} cancel={api.cancel} onSubmit={submit}>
            <Field label={t('title')} error={failed('title')}>
                {(field) => <Input name="title" required={true} maxLength={500} dir="auto" {...field} />}
            </Field>
            <Field label={t('priority')} error={failed('priority')}>
                {(field) => (
                    <select name="priority" defaultValue="" className={`${control} h-9`} {...field}>
                        <option value="">{t('none')}</option>
                        {priorities.map((priority) => (
                            <option key={priority} value={priority}>
                                {t(priority)}
                            </option>
                        ))}
                    </select>
                )}
            </Field>
            <Field label={t('dueDate')} error={failed('due_date')}>
                {(field) => <Input name="due_date" type="date" {...field} />}
            </Field>
            <Field label={t('description')} error={failed('description')}>
                {(field) => <textarea name="description" rows={5} dir="auto" className={control} {...field} />}
            </Field>
        </EntityCreateForm>
    );
}
