import { ListChecks } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { CardBody, CardTitle, Chip, cardFact, cardFactIcon } from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useNoteDate } from './date-label';
import type { Note } from './types';

// Ported from Enan's NoteRow (NOTES-B02): the title, then a small trailing cluster of the first two
// tags (as a person's card shows them), the type, an Archived mark, and the date in words.
export function NoteRow({ note, today }: { note: Note; today: string }) {
    const t = useTranslations('notes');
    const date = useNoteDate(today);
    const committee = useCommitteeLabel();
    const counts = { open: note.open_tasks, done: note.done_tasks };
    const tasks = note.open_tasks + note.done_tasks;

    return (
        <span className="flex min-w-0 flex-1 items-center gap-3 max-sm:flex-wrap">
            <CardBody>
                <CardTitle>{note.title}</CardTitle>
            </CardBody>
            <span className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                {/* NOTES-B09: what came out of the note, and how much of it is done. */}
                {tasks > 0 && (
                    <span className={cn(cardFact, 'tabular-nums')} title={t('taskCounts', counts)}>
                        <ListChecks className={cardFactIcon} aria-hidden={true} />
                        <span aria-hidden={true}>{`${note.done_tasks}/${tasks}`}</span>
                        <span className="sr-only">{t('taskCounts', counts)}</span>
                    </span>
                )}
                {note.committee && (
                    <span className="max-w-40 truncate text-xs text-accent" title={committee(note.committee)}>
                        <bdi>{committee(note.committee)}</bdi>
                    </span>
                )}
                {note.tags.slice(0, 2).map((tag) => (
                    <span key={tag} className="contents max-sm:hidden">
                        <Chip>{tag}</Chip>
                    </span>
                ))}
                {note.note_type && <Chip>{t(note.note_type)}</Chip>}
                {note.archived_at && <Chip>{t('archivedChip')}</Chip>}
                <time dateTime={note.note_date} className="px-1 text-xs text-text-muted tabular-nums">
                    {date(note.note_date)}
                </time>
            </span>
        </span>
    );
}
