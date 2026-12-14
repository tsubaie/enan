import { AlarmClock, CalendarDays, Landmark, NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import {
    CardBody,
    CardExcerpt,
    CardProgress,
    CardRow,
    CardTitle,
    CardTrail,
    CardTrailLine,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useDueLabel } from './due-label';
import { progressOf, type Task } from './types';

// Uniform single-row task card: title + quiet inline excerpt at the start, balanced metadata
// cluster (context, subtasks, status, priority, due pill, owner avatar) at the trailing end.
export function TaskRow({ task, today }: { task: Task; today: string }) {
    const t = useTranslations('tasks');
    const excerpt = task.description?.replace(/\s+/gu, ' ').trim();
    const due = useDueLabel(today)(task);
    const progress = progressOf(task);
    const committee = useCommitteeLabel();
    const plainDate = usePlainDate();
    const status = task.status !== 'next_action' && task.status !== 'completed' && task.status !== 'closed';
    // What the task belongs to sits on its own line, under what needs attention.
    const hasContext = Boolean(task.committee || task.source_note || progress);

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
            <CardBody>
                <CardTitle done={task.status === 'completed'}>{task.title}</CardTitle>
                {excerpt && <CardExcerpt>{excerpt}</CardExcerpt>}
            </CardBody>
            <CardTrail stacked={hasContext}>
                <CardTrailLine>
                    {status && (
                        <Chip className="max-sm:h-auto max-sm:bg-transparent max-sm:px-0 max-sm:text-text-muted/80 max-sm:ring-0">
                            {t(task.status)}
                        </Chip>
                    )}
                    <TaskPriorityMark priority={task.priority} />
                    {task.snoozed_until && (
                        <time
                            dateTime={task.snoozed_until}
                            className="inline-flex h-6 shrink-0 items-center gap-1 rounded-full bg-accent/12 px-2.5 text-xs font-medium text-accent tabular-nums max-sm:h-auto max-sm:bg-transparent max-sm:px-0"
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
                                'inline-flex h-6 shrink-0 items-center gap-1 rounded-full px-2.5 text-xs tabular-nums max-sm:h-auto max-sm:bg-transparent max-sm:px-0 max-sm:ring-0',
                                due.tone === 'danger' && 'bg-danger/12 font-medium text-danger max-sm:bg-transparent',
                                due.tone === 'accent' && 'bg-accent/12 font-medium text-accent max-sm:bg-transparent',
                                !due.tone && 'bg-text/[0.06] text-text-muted ring-1 ring-text/[0.06] ring-inset',
                            )}
                        >
                            <CalendarDays className={cardFactIcon} aria-hidden={true} />
                            {due.label}
                        </time>
                    )}
                    {task.owner && (
                        <span
                            className="inline-flex shrink-0 items-center max-sm:ms-auto @max-3xl:order-last"
                            title={
                                task.owner.deleted ? t('ownerInTrash', { name: task.owner.name }) : task.owner.full_name
                            }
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
                </CardTrailLine>
                {hasContext && (
                    <CardTrailLine>
                        {task.committee && (
                            <span
                                className={cn(cardFact, 'max-w-36 text-accent max-lg:hidden')}
                                title={committee(task.committee)}
                            >
                                <Landmark className={cardFactIcon} aria-hidden={true} />
                                <bdi className="truncate">{committee(task.committee)}</bdi>
                            </span>
                        )}
                        {task.source_note && (
                            <span className={cn(cardFact, 'max-w-32 max-lg:hidden')}>
                                <NotebookPen className={cardFactIcon} aria-hidden={true} />
                                <bdi className="truncate">
                                    {task.source_note.deleted ? t('noteTrashed') : task.source_note.title}
                                </bdi>
                            </span>
                        )}
                        {progress && (
                            <CardProgress done={progress.done} total={progress.total} label={t('progress', progress)} />
                        )}
                    </CardTrailLine>
                )}
            </CardTrail>
        </CardRow>
    );
}

// Only urgent and high are marked, so the eye lands on what needs it; medium and low live in the
// record and leave the card quiet.
function TaskPriorityMark({ priority }: { priority: Task['priority'] }) {
    const t = useTranslations('tasks');

    if (priority !== 'urgent' && priority !== 'high') {
        return null;
    }

    return (
        <span
            className={cn(
                'inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium max-sm:h-auto max-sm:bg-transparent max-sm:px-0',
                priority === 'urgent'
                    ? 'bg-danger/12 text-danger max-sm:bg-transparent'
                    : 'bg-warning/12 text-warning max-sm:bg-transparent',
            )}
        >
            <span aria-hidden={true} className="size-1.5 rounded-full bg-current" />
            {t(priority)}
        </span>
    );
}
