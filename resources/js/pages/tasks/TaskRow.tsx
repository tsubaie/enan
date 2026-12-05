import { Avatar } from '@/components/Avatar';
import { CalendarDays, Landmark, ListChecks, NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { CardBody, CardExcerpt, CardFacts, CardTitle, cardFact, cardFactIcon } from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useDueLabel } from './due-label';
import type { Task } from './types';

// Ported from Enan's TaskRow: a card reads top to bottom like a note: the title, a line of the
// description, then the facts that decide what to do with it.
export function TaskRow({ task, today }: { task: Task; today: string }) {
    const t = useTranslations('tasks');
    const excerpt = task.description?.replace(/\s+/gu, ' ').trim();
    const due = useDueLabel(today)(task);
    const committee = useCommitteeLabel();
    const status = task.status !== 'next_action' && task.status !== 'completed';

    return (
        <CardBody>
            <CardTitle done={task.status === 'completed'} after={<TaskPriorityMark priority={task.priority} />}>
                {task.title}
            </CardTitle>
            {excerpt && <CardExcerpt>{excerpt}</CardExcerpt>}
            <CardFacts>
                {due && task.due_date && (
                    <time
                        dateTime={task.due_date}
                        title={due.absolute}
                        className={cn(
                            cardFact,
                            'tabular-nums',
                            due.tone === 'danger' && 'font-medium text-danger',
                            due.tone === 'accent' && 'font-medium text-accent',
                        )}
                    >
                        <CalendarDays className={cardFactIcon} aria-hidden={true} />
                        {due.label}
                    </time>
                )}
                {status && <span className={cardFact}>{t(task.status)}</span>}
                {task.owner && (
                    <span className={cardFact}>
                        {/* PEOPLE-B15: the owner's own mark, so whose task it is reads by colour down the list. */}
                        <Avatar
                            name={task.owner.full_name}
                            hue={task.owner.color_hue}
                            letters={task.owner.initials}
                            size="xs"
                        />
                        <bdi className="truncate">
                            {task.owner.deleted ? t('ownerInTrash', { name: task.owner.name }) : task.owner.name}
                        </bdi>
                    </span>
                )}
                {task.committee && (
                    <span className={cn(cardFact, 'text-accent')} title={committee(task.committee)}>
                        <Landmark className={cardFactIcon} aria-hidden={true} />
                        <bdi className="truncate">{committee(task.committee)}</bdi>
                    </span>
                )}
                {task.source_note && (
                    <span className={cardFact}>
                        <NotebookPen className={cardFactIcon} aria-hidden={true} />
                        <bdi className="truncate">
                            {task.source_note.deleted ? t('noteTrashed') : task.source_note.title}
                        </bdi>
                    </span>
                )}
                {task.subtasks && (
                    <span className={cn(cardFact, 'tabular-nums')} title={t('progress', task.subtasks)}>
                        <ListChecks className={cardFactIcon} aria-hidden={true} />
                        <span aria-hidden={true}>{t('progressShort', task.subtasks)}</span>
                        <span className="sr-only">{t('progress', task.subtasks)}</span>
                    </span>
                )}
            </CardFacts>
        </CardBody>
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
                'inline-flex shrink-0 items-center gap-1.5 text-xs leading-none font-normal',
                priority === 'urgent' ? 'text-danger' : 'text-warning',
            )}
        >
            <span aria-hidden={true} className="size-1.5 rounded-full bg-current" />
            {t(priority)}
        </span>
    );
}
