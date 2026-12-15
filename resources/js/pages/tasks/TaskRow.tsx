import { AlarmClock, CalendarDays, NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import {
    CardBody,
    CardMetadata,
    CardSummary,
    CardRow,
    CardTitle,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useDueLabel } from './due-label';
import { progressOf, type Task } from './types';

export function TaskRow({ task, today }: { task: Task; today: string }) {
    const t = useTranslations('tasks');
    const due = useDueLabel(today)(task);
    const progress = progressOf(task);
    const checklist = Boolean(progress?.total);
    const committee = useCommitteeLabel();
    const plainDate = usePlainDate();
    const status = task.status !== 'next_action' && task.status !== 'completed' && task.status !== 'closed';
    if (task.subtask_only) {
        return (
            <CardRow>
                <CardBody>
                    <CardTitle>{task.title}</CardTitle>
                </CardBody>
            </CardRow>
        );
    }

    return (
        <CardRow>
            <CardSummary
                title={task.title}
                done={task.status === 'completed'}
                description={task.description}
                committee={task.committee ? committee(task.committee) : undefined}
            >
                {task.source_note && (
                    <span className={cn(cardFact, 'max-w-full shrink')}>
                        <NotebookPen className={cardFactIcon} aria-hidden={true} />
                        <bdi className="truncate">
                            {task.source_note.deleted ? t('noteTrashed') : task.source_note.title}
                        </bdi>
                    </span>
                )}
            </CardSummary>
            <CardMetadata
                progress={progress && { ...progress, label: t('progress', progress) }}
                state={
                    <>
                        {status &&
                            (checklist ? (
                                <Chip>{t(task.status)}</Chip>
                            ) : (
                                <span className="text-xs text-text-muted">{t(task.status)}</span>
                            ))}
                        <TaskPriorityMark priority={task.priority} checklist={checklist} />
                    </>
                }
            >
                {task.snoozed_until && (
                    <time
                        dateTime={task.snoozed_until}
                        className="inline-flex max-w-full items-center gap-1 rounded-lg bg-accent/12 px-2.5 text-xs font-medium text-accent tabular-nums max-sm:h-auto max-sm:bg-transparent max-sm:px-0"
                    >
                        <AlarmClock className={cardFactIcon} aria-hidden={true} />
                        {t('snoozedUntil', { date: plainDate(task.snoozed_until) })}
                    </time>
                )}
                {due && task.due_date && (
                    <time
                        dateTime={task.due_date}
                        title={due.absolute}
                        className={cn(
                            '@3xl:order-last inline-flex h-6 shrink-0 items-center justify-center gap-1 rounded-lg px-2.5 text-xs tabular-nums @3xl:min-w-24 max-sm:h-auto max-sm:bg-transparent max-sm:px-0 max-sm:ring-0',
                            due.tone === 'danger' && 'bg-danger/12 font-medium text-danger max-sm:bg-transparent',
                            due.tone === 'accent' && 'bg-accent/12 font-medium text-accent max-sm:bg-transparent',
                            due.tone === 'muted' && 'text-text-muted',
                        )}
                    >
                        <CalendarDays className={cardFactIcon} aria-hidden={true} />
                        {due.label}
                    </time>
                )}
                {task.owner && (
                    <span
                        className="inline-flex shrink-0 items-center max-sm:ms-auto @max-3xl:order-last"
                        title={task.owner.deleted ? t('ownerInTrash', { name: task.owner.name }) : task.owner.full_name}
                    >
                        {/* PEOPLE-B15: the owner's own mark, so whose task it is reads by colour down the list. */}
                        <Avatar
                            name={task.owner.full_name}
                            hue={task.owner.color_hue}
                            letters={task.owner.initials}
                            size="xs"
                        />
                    </span>
                )}
            </CardMetadata>
        </CardRow>
    );
}

// Only urgent and high are marked, so the eye lands on what needs it; medium and low live in the
// record and leave the card quiet.
function TaskPriorityMark({ priority, checklist }: { priority: Task['priority']; checklist: boolean }) {
    const t = useTranslations('tasks');

    if (priority !== 'urgent' && priority !== 'high') {
        return null;
    }

    return (
        <span
            className={cn(
                'inline-flex shrink-0 items-center gap-1.5 text-xs font-medium',
                checklist && 'h-6 rounded-full px-2.5',
                checklist && (priority === 'urgent' ? 'bg-danger/12' : 'bg-warning/12'),
                priority === 'urgent' ? 'text-danger' : 'text-warning',
            )}
        >
            <span aria-hidden={true} className="size-1.5 rounded-full bg-current" />
            {t(priority)}
        </span>
    );
}
