import { Flag } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect, type Choice } from '@/components/ChoiceSelect';
import { DatePicker } from '@/components/DatePicker';
import { cn } from '@/lib/cn';

import { useDueLabel } from './due-label';
import { openStatuses, priorities, type TaskPriority, type TaskStatus } from './types';

type Size = 'sm' | 'default';

// Ported from Enan's TaskPickers: the priority picker shows a tinted flag before the label, so the
// state reads at a glance in the trigger and in the list.
const priorityTone: Record<TaskPriority, string> = {
    urgent: 'text-danger',
    high: 'text-warning',
    medium: 'text-accent',
    low: 'text-text-muted',
};

function Option({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
    return (
        <span className="flex min-w-0 items-center gap-2">
            {icon}
            <span className="truncate">{children}</span>
        </span>
    );
}

type PickerProps<V> = {
    value: V;
    onChange: (value: V) => void;
    name?: string;
    id?: string;
    size?: Size;
};

// TASKS-B02: completing is its own action, so "Completed" is listed only for a task that is.
export function StatusSelect({ value, onChange, name, id, size }: PickerProps<TaskStatus>) {
    const t = useTranslations('tasks');
    const statuses = value === 'completed' ? (['completed', ...openStatuses] as TaskStatus[]) : openStatuses;

    return (
        <ChoiceSelect
            items={statuses.map((status) => ({
                value: status,
                text: t(status),
                label: <Option>{t(status)}</Option>,
            }))}
            value={value}
            label={t('status')}
            name={name}
            id={id}
            size={size}
            onChange={onChange}
        />
    );
}

export function PrioritySelect({ value, onChange, name, id, size }: PickerProps<TaskPriority | ''>) {
    const t = useTranslations('tasks');
    const items: Choice<TaskPriority | ''>[] = [
        { value: '', text: t('none'), label: <Option>{t('none')}</Option> },
        ...priorities.map((priority) => ({
            value: priority,
            text: t(priority),
            label: <Option icon={<Flag className={cn('size-4', priorityTone[priority])} />}>{t(priority)}</Option>,
        })),
    ];

    return (
        <ChoiceSelect
            items={items}
            value={value}
            label={t('priority')}
            name={name}
            id={id}
            size={size}
            onChange={onChange}
        />
    );
}

/** Due date with the same tone as the list's wording: overdue in danger, today in the accent. */
export function DueDateField({
    value,
    onChange,
    today,
    name,
    id,
    size,
}: PickerProps<string | null> & { today: string }) {
    const t = useTranslations('tasks');
    const band = !value ? null : value < today ? 'overdue' : value === today ? 'today' : 'later';
    const due = useDueLabel(today)({ due_date: value, band });

    return (
        <DatePicker
            value={value}
            onChange={onChange}
            today={today}
            label={t('dueDate')}
            name={name}
            id={id}
            size={size}
            tone={due?.tone}
            clearable={true}
        />
    );
}
