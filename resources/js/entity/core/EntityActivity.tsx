import {
    ArchiveRestore,
    ArrowUpDown,
    Check,
    ChevronDown,
    Circle,
    CornerLeftUp,
    FolderPlus,
    Pencil,
    Plus,
    RotateCcw,
    Trash2,
    Undo2,
    type LucideIcon,
} from 'lucide-react';
import { useId, useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import type { Activity } from './types';

type Props = {
    /** What was done to the record, newest first, as the audit log holds it. */
    entries: Activity[];
    /** When the record was made, which closes the timeline. */
    createdAt?: string | undefined;
};

const icons: Record<string, LucideIcon> = {
    created: Plus,
    updated: Pencil,
    completed: Check,
    completion_undone: Undo2,
    reopened: RotateCcw,
    deleted: Trash2,
    restored: ArchiveRestore,
    promoted: CornerLeftUp,
    grouped: FolderPlus,
    subtasks_reordered: ArrowUpDown,
};

// EP-B49: a record's history as a timeline, read from the audit log: what happened, who did it and
// when. It is closed until its heading is pressed. The action is `kind.verb` (`task.completed`);
// the verb picks the mark and is worded from the shared `activity` messages.
export function EntityActivity({ entries, createdAt }: Props) {
    const t = useTranslations('common');
    const format = useFormatter();
    const [open, setOpen] = useState(false);
    const list = useId();
    const now = new Date();
    const rows = createdAt ? [...entries, { action: 'record.created', actor: null, at: createdAt }] : entries;

    if (rows.length === 0) {
        return null;
    }

    return (
        <section className="grid min-w-0 gap-3">
            <h3 className="flex">
                <button
                    type="button"
                    aria-expanded={open}
                    aria-controls={list}
                    className="-my-1 flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium text-text-muted outline-none hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                    onClick={() => setOpen(!open)}
                >
                    {t('activity.title')}
                    <ChevronDown
                        aria-hidden={true}
                        className={cn(
                            'size-3.5 transition-transform motion-reduce:transition-none',
                            open && 'rotate-180',
                        )}
                    />
                </button>
            </h3>
            {open && (
                <ol id={list} className="grid px-2">
                    {rows.map((entry, index) => {
                        const verb = entry.action.split('.').at(-1) ?? '';
                        const Icon = icons[verb] ?? Circle;
                        const when = new Date(entry.at);

                        return (
                            <li
                                key={`${entry.action}:${entry.at}`}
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
                                    className="flex size-7 shrink-0 items-center justify-center rounded-full border bg-surface-raised text-text-muted"
                                >
                                    <Icon className="size-3.5" />
                                </span>
                                <div className="grid min-w-0 gap-0.5 pt-0.5">
                                    <span className="text-sm">
                                        {t.has(`activity.${verb}`) ? t(`activity.${verb}`) : entry.action}
                                    </span>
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
            )}
        </section>
    );
}
