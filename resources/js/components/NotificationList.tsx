import {
    AlarmClock,
    Clock,
    ListChecks,
    type LucideIcon,
    MessageSquare,
    Mic,
    NotebookPen,
    Target,
    TriangleAlert,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';
import { useDateTime, useRelativeTime } from '@/lib/format';

export type NoticeKind =
    | 'task.assigned'
    | 'task.due_today'
    | 'task.overdue'
    | 'task.snooze_ended'
    | 'note.mentioned'
    | 'comment.mentioned'
    | 'kpi.off_target'
    | 'kpi.reading_due'
    | 'ai.model_retiring'
    | 'ai.budget_warning'
    | 'ai.budget_reached'
    | 'voice.ready';

export type Notice = {
    id: string;
    kind: NoticeKind;
    /** The record's name as it is now. */
    title: string;
    /** Who caused it; nobody for a reminder. */
    actor: string | null;
    created_at: string;
    read: boolean;
};

type Sentence =
    | 'taskAssigned'
    | 'taskDueToday'
    | 'taskOverdue'
    | 'taskSnoozeEnded'
    | 'noteMentioned'
    | 'commentMentioned'
    | 'kpiOffTarget'
    | 'kpiReadingDue'
    | 'aiModelRetiring'
    | 'aiBudgetWarning'
    | 'aiBudgetReached'
    | 'voiceReady';

const tones = {
    danger: 'bg-danger-soft text-danger',
    warning: 'bg-warning-soft text-warning',
    info: 'bg-accent-soft text-accent',
};

// Ported from Enan's NotificationRow: what happened decides the mark and how loudly it speaks.
const looks: Record<NoticeKind, { icon: LucideIcon; tone: keyof typeof tones; sentence: Sentence }> = {
    'task.assigned': { icon: ListChecks, tone: 'info', sentence: 'taskAssigned' },
    'task.due_today': { icon: Clock, tone: 'warning', sentence: 'taskDueToday' },
    'task.overdue': { icon: AlarmClock, tone: 'danger', sentence: 'taskOverdue' },
    'task.snooze_ended': { icon: AlarmClock, tone: 'info', sentence: 'taskSnoozeEnded' },
    'note.mentioned': { icon: NotebookPen, tone: 'info', sentence: 'noteMentioned' },
    'comment.mentioned': { icon: MessageSquare, tone: 'info', sentence: 'commentMentioned' },
    'kpi.off_target': { icon: Target, tone: 'danger', sentence: 'kpiOffTarget' },
    'kpi.reading_due': { icon: Target, tone: 'info', sentence: 'kpiReadingDue' },
    'ai.model_retiring': { icon: TriangleAlert, tone: 'warning', sentence: 'aiModelRetiring' },
    'ai.budget_warning': { icon: TriangleAlert, tone: 'warning', sentence: 'aiBudgetWarning' },
    'ai.budget_reached': { icon: TriangleAlert, tone: 'danger', sentence: 'aiBudgetReached' },
    'voice.ready': { icon: Mic, tone: 'info', sentence: 'voiceReady' },
};

type Props = {
    notices: Notice[];
    /** NOTIF-B05: opening a line reads it and goes to its record. */
    onOpen: (notice: Notice) => void;
    className?: string;
};

// Ported from Enan's NotificationList (NOTIF-B07, B09): the same lines in the bell and on the page.
export function NotificationList({ notices, onOpen, className }: Props) {
    return (
        <ul className={cn('grid gap-0.5', className)}>
            {notices.map((notice) => (
                <li key={notice.id}>
                    <NotificationRow notice={notice} onOpen={onOpen} />
                </li>
            ))}
        </ul>
    );
}

function NotificationRow({ notice, onOpen }: { notice: Notice; onOpen: (notice: Notice) => void }) {
    const t = useTranslations('common.notifications');
    const ago = useRelativeTime();
    const moment = useDateTime();
    const { icon: Icon, tone, sentence } = looks[notice.kind];

    return (
        <button
            type="button"
            className={cn(
                'press-wash flex w-full items-start gap-3 rounded-xl px-3 py-3 text-start transition-colors outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50',
                !notice.read && 'bg-accent-soft/40',
            )}
            onClick={() => onOpen(notice)}
        >
            <span
                aria-hidden={true}
                className={cn('inline-flex size-8 shrink-0 items-center justify-center rounded-full', tones[tone])}
            >
                <Icon className="size-4" strokeWidth={1.75} />
            </span>
            <span className="grid min-w-0 flex-1 gap-0.5">
                <span
                    dir="auto"
                    className={cn(
                        'line-clamp-2 text-sm leading-relaxed wrap-anywhere',
                        notice.read ? 'font-light text-text-muted' : 'text-text',
                    )}
                >
                    {t(sentence, { actor: notice.actor ?? t('someone'), title: notice.title })}
                </span>
                <time
                    dateTime={notice.created_at}
                    title={moment(notice.created_at)}
                    className="text-xs font-light text-text-muted"
                >
                    {ago(notice.created_at)}
                </time>
            </span>
            {!notice.read && (
                <span className="mt-1.5 size-2 shrink-0 rounded-full bg-accent">
                    <span className="sr-only">{t('new')}</span>
                </span>
            )}
        </button>
    );
}
