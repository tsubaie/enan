import {
    ArchiveRestore,
    ArrowUpDown,
    CalendarDays,
    Check,
    Circle,
    CircleDot,
    CornerLeftUp,
    Flag,
    FolderPlus,
    History,
    Pencil,
    Plus,
    RotateCcw,
    Trash2,
    Undo2,
    type LucideIcon,
} from 'lucide-react';
import { useFormatter, useTranslations } from 'use-intl';

import { AuditDiff } from '@/components/AuditDiff';
import { Button } from '@/components/Button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';

import type { Activity } from './types';

type Props = {
    /** What was done to the record, newest first, as the audit log holds it. */
    entries: Activity[];
    /** When the record was made, which closes the timeline. */
    createdAt?: string | undefined;
};

const icons: Record<string, LucideIcon> = {
    created: Plus,
    added: Plus,
    updated: Pencil,
    completed: Check,
    completion_undone: Undo2,
    reopened: RotateCcw,
    deleted: Trash2,
    restored: ArchiveRestore,
    promoted: CornerLeftUp,
    grouped: FolderPlus,
    subtasks_reordered: ArrowUpDown,
    title_changed: Pencil,
    description_changed: Pencil,
    status_changed: CircleDot,
    priority_changed: Flag,
    due_date_changed: CalendarDays,
};

// EP-B49: a record's history as a timeline, read from the audit log: what happened, who did it and
// when. It waits behind one quiet button on the record's last line and opens over the record, so a
// record that is only being read carries none of it. The action is `kind.verb` (`task.completed`,
// or `subtask.completed` with the subtask's name in `about`); the verb picks the mark, and the
// wording comes from the shared `activity` messages.
export function EntityActivity({ entries, createdAt }: Props) {
    const t = useTranslations('common');
    const format = useFormatter();
    const now = new Date();
    const rows: Activity[] = createdAt
        ? [...entries, { action: 'record.created', actor: null, at: createdAt }]
        : entries;

    if (rows.length === 0) {
        return null;
    }

    const label = (entry: Activity, verb: string) => {
        if (t.has(`activity.${entry.action}`)) {
            return t(`activity.${entry.action}`);
        }
        if (entry.about) {
            return t('activity.subtask.updated');
        }

        return t.has(`activity.${verb}`) ? t(`activity.${verb}`) : entry.action;
    };

    return (
        <Popover>
            <PopoverTrigger
                render={
                    <Button
                        variant="ghost"
                        size="sm"
                        className="-my-1 text-xs text-text-muted data-[popup-open]:text-text"
                    />
                }
            >
                <History aria-hidden={true} />
                {t('activity.title')}
            </PopoverTrigger>
            <PopoverContent
                side="top"
                align="end"
                className="activity-popover max-h-[min(30rem,70dvh)] w-80 overflow-y-auto p-4"
            >
                <h3 className="mb-3 border-b border-border pb-3 text-sm font-semibold text-text">
                    {t('activity.title')}
                </h3>
                <ol className="grid">
                    {rows.map((entry, index) => {
                        const verb = entry.action.split('.').at(-1) ?? '';
                        // Any field's own edit (`name_changed`, `tags_changed`) is an edit.
                        const Icon = icons[verb] ?? (verb.endsWith('_changed') ? Pencil : Circle);
                        const when = new Date(entry.at);

                        return (
                            <li
                                key={`${entry.action}:${entry.at}:${entry.about ?? ''}`}
                                className="relative flex min-w-0 gap-3 pb-4 last:pb-0"
                            >
                                {index < rows.length - 1 && (
                                    <span
                                        aria-hidden={true}
                                        className="absolute start-3.5 top-8 bottom-1 w-px bg-border"
                                    />
                                )}
                                <span
                                    aria-hidden={true}
                                    className="flex size-7 shrink-0 items-center justify-center rounded-full bg-accent-soft text-accent"
                                >
                                    <Icon className="size-3.5" />
                                </span>
                                <div className="grid min-w-0 gap-0.5 pt-0.5">
                                    <span className="flex flex-wrap gap-x-1.5 text-sm">
                                        <span className="font-medium">{label(entry, verb)}</span>
                                        {entry.about && <bdi className="min-w-0 text-text-muted">{entry.about}</bdi>}
                                    </span>
                                    <AuditDiff changes={entry.changes} />
                                    <span className="flex flex-wrap gap-x-1.5 text-xs text-text-muted">
                                        {entry.actor && (
                                            <>
                                                <bdi>{entry.actor}</bdi>
                                                <span aria-hidden={true}>·</span>
                                            </>
                                        )}
                                        <time
                                            dateTime={entry.at}
                                            title={format.dateTime(when, { dateStyle: 'medium', timeStyle: 'short' })}
                                        >
                                            {format.relativeTime(when, now)}
                                        </time>
                                    </span>
                                </div>
                            </li>
                        );
                    })}
                </ol>
            </PopoverContent>
        </Popover>
    );
}
