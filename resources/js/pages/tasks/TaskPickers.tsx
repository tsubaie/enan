import { Avatar } from '@/components/Avatar';
import { CheckCircle2, Clock, Flag, Inbox, Moon, Play, XCircle, type LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect, type Choice } from '@/components/ChoiceSelect';
import { DatePicker } from '@/components/DatePicker';
import { cn } from '@/lib/cn';

import { useDueLabel } from './due-label';
import { openStatuses, priorities, type Assignee, type Task, type TaskPriority, type TaskStatus } from './types';

type Size = 'sm' | 'default';

// Ported from Enan's TaskPickers: the status picker shows a coloured dot and its icon before the
// label, and the priority picker a tinted flag, so the state reads at a glance in the trigger and
// in the list.
const statusIcons: Record<TaskStatus, LucideIcon> = {
    inbox: Inbox,
    next_action: Play,
    waiting_on: Clock,
    someday: Moon,
    completed: CheckCircle2,
    closed: XCircle,
};

const statusTone: Record<TaskStatus, string> = {
    inbox: 'bg-text-muted',
    next_action: 'bg-accent',
    waiting_on: 'bg-warning',
    someday: 'bg-text-muted/60',
    completed: 'bg-success',
    closed: 'bg-text-muted/60',
};

const priorityTone: Record<TaskPriority, string> = {
    urgent: 'text-danger',
    high: 'text-warning',
    medium: 'text-accent',
    low: 'text-text-muted',
};

function Option({ dot, icon, children }: { dot?: string; icon?: ReactNode; children: ReactNode }) {
    return (
        <span className="flex min-w-0 items-center gap-2">
            {dot && <span className={cn('size-2 shrink-0 rounded-full', dot)} aria-hidden={true} />}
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

// TASKS-B02: completing and closing are their own actions, so they are listed only for a task already in that state.
export function StatusSelect({ value, onChange, name, id, size }: PickerProps<TaskStatus>) {
    const t = useTranslations('tasks');
    const statuses =
        value === 'completed' || value === 'closed' ? ([value, ...openStatuses] as TaskStatus[]) : openStatuses;

    return (
        <ChoiceSelect
            items={statuses.map((status) => {
                const Icon = statusIcons[status];

                return {
                    value: status,
                    text: t(status),
                    label: (
                        <Option dot={statusTone[status]} icon={<Icon className="size-4 text-text-muted" />}>
                            {t(status)}
                        </Option>
                    ),
                };
            })}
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

// TASKS-B10: the people a task can be given to. An owner who can no longer be chosen (in the trash, or
// no longer assignable) is still listed while they hold the task, so the record says who has it.
export function OwnerSelect({
    value,
    onChange,
    people,
    owner = null,
    name,
    id,
    size,
}: PickerProps<string> & { people: Assignee[]; owner?: Task['owner'] }) {
    const t = useTranslations('tasks');
    const held = owner && !people.some((person) => person.id === owner.id);
    const items: Choice[] = [
        { value: '', text: t('unassigned'), label: <Option>{t('unassigned')}</Option> },
        ...(held ? [{ ...owner, name: owner.deleted ? t('ownerInTrash', { name: owner.name }) : owner.name }] : []),
        ...people,
    ].map((item) =>
        'id' in item
            ? {
                  value: item.id,
                  text: item.name,
                  // PEOPLE-B15: each person with their own mark, in the list and in the fact it fills.
                  label: (
                      <Option
                          icon={<Avatar name={item.full_name} hue={item.color_hue} letters={item.initials} size="xs" />}
                      >
                          {item.name}
                      </Option>
                  ),
              }
            : item,
    );

    return (
        <ChoiceSelect
            items={items}
            value={value}
            label={t('owner')}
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
            note={band === 'overdue' ? t('overdue') : band === 'today' ? t('today') : undefined}
            clearable={true}
        />
    );
}

export function TaskProperty({
    icon: Icon,
    label,
    id,
    tone,
    children,
}: {
    icon: LucideIcon;
    label: string;
    id: string;
    tone?: 'completed' | 'status' | 'urgent' | 'high' | undefined;
    children: ReactNode;
}) {
    return (
        <div className="grid min-w-0 grid-cols-[34%_minmax(0,1fr)] items-center gap-1 @min-[25rem]:grid-cols-[9.5rem_minmax(0,1fr)]">
            <label
                className="flex cursor-pointer items-center gap-2 px-1 text-sm text-text-muted @min-[25rem]:px-2"
                htmlFor={id}
            >
                <Icon aria-hidden className="size-4 shrink-0 max-[365px]:hidden" />
                {label}
            </label>
            <div className="min-w-0" data-property-tone={tone}>
                {children}
            </div>
        </div>
    );
}
