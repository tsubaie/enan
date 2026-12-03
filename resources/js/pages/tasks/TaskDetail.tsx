import type { ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { useDueLabel } from './due-label';
import type { TaskRecord } from './types';

// The record reads as a record: a heading, its properties as facts, then the description. Editing
// in place arrives with autosave (EP-B25).
export function TaskDetail({ task, today }: { task: TaskRecord; today: string }) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const format = useFormatter();
    const due = useDueLabel(today)(task);

    return (
        <div className="grid min-w-0 gap-6">
            <h2
                tabIndex={-1}
                dir="auto"
                className={cn(
                    'plaintext text-xl font-semibold outline-none',
                    task.status === 'completed' && 'text-text-muted line-through',
                )}
            >
                {task.title}
            </h2>
            <dl className="grid gap-3 text-sm">
                <Fact label={t('status')}>{t(task.status)}</Fact>
                <Fact label={t('priority')} unset={!task.priority}>
                    {task.priority ? t(task.priority) : t('none')}
                </Fact>
                <Fact label={t('dueDate')} unset={!due}>
                    {due ? (
                        <>
                            {due.absolute}
                            {due.tone !== 'muted' && (
                                <span
                                    className={cn(
                                        'ms-3 font-medium',
                                        due.tone === 'danger' ? 'text-danger' : 'text-accent',
                                    )}
                                >
                                    {due.label}
                                </span>
                            )}
                        </>
                    ) : (
                        common('noDate')
                    )}
                </Fact>
            </dl>
            {task.description && (
                <p dir="auto" className="plaintext text-sm leading-relaxed whitespace-pre-wrap">
                    {task.description}
                </p>
            )}
            <p className="border-t pt-4 text-xs text-text-muted">
                {common('updated', {
                    date: format.dateTime(new Date(task.updated_at), { dateStyle: 'medium', timeStyle: 'short' }),
                })}
            </p>
        </div>
    );
}

function Fact({ label, unset = false, children }: { label: string; unset?: boolean; children: ReactNode }) {
    return (
        <div className="grid grid-cols-[7.5rem_minmax(0,1fr)] items-baseline gap-3">
            <dt className="text-text-muted">{label}</dt>
            <dd className={cn('min-w-0', unset && 'text-text-muted')}>{children}</dd>
        </div>
    );
}
