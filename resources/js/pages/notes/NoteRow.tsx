import { CalendarDays } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { CardMetadata, CardRow, CardSummary, Chip, cardFactIcon } from '@/entity/core/Card';
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useNoteDate } from './date-label';
import type { Note } from './types';

export function NoteRow({ note, today }: { note: Note; today: string }) {
    const t = useTranslations('notes');
    const date = useNoteDate(today);
    const committee = useCommitteeLabel();
    const counts = { open: note.open_tasks, done: note.done_tasks };
    const tasks = note.open_tasks + note.done_tasks;

    return (
        <CardRow>
            <CardSummary title={note.title} committee={note.committee ? committee(note.committee) : undefined} />
            <CardMetadata
                progress={tasks ? { done: note.done_tasks, total: tasks, label: t('taskCounts', counts) } : undefined}
                state={
                    <>
                        {note.note_type && <Chip>{t(note.note_type)}</Chip>}
                        {note.archived_at && <Chip>{t('archivedChip')}</Chip>}
                    </>
                }
            >
                {note.tags.slice(0, 2).map((tag) => (
                    <Chip key={tag} className="max-sm:hidden">
                        {tag}
                    </Chip>
                ))}
                <time
                    dateTime={note.note_date}
                    className="inline-flex items-center gap-1 text-xs text-text-muted tabular-nums"
                >
                    <CalendarDays className={cardFactIcon} aria-hidden />
                    {date(note.note_date)}
                </time>
            </CardMetadata>
        </CardRow>
    );
}
