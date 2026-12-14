import { Landmark } from 'lucide-react';
import { useTranslations } from 'use-intl';

import {
    CardBody,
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
import { useCommitteeLabel } from '@/pages/committees/CommitteePicker';

import { useNoteDate } from './date-label';
import type { Note } from './types';

// Ported from Enan's NoteRow (NOTES-B02): uniform single-row card with title at the start and
// committee, tags, type, task progress, archived flag, and date at the trailing end.
export function NoteRow({ note, today }: { note: Note; today: string }) {
    const t = useTranslations('notes');
    const date = useNoteDate(today);
    const committee = useCommitteeLabel();
    const counts = { open: note.open_tasks, done: note.done_tasks };
    const tasks = note.open_tasks + note.done_tasks;
    // What the note belongs to sits on its own line, under what it is and when.
    const hasContext = Boolean(note.committee || note.tags.length > 0 || tasks > 0);

    return (
        <CardRow>
            <CardBody>
                <CardTitle>{note.title}</CardTitle>
            </CardBody>
            <CardTrail stacked={hasContext}>
                <CardTrailLine>
                    {note.note_type && <Chip>{t(note.note_type)}</Chip>}
                    {note.archived_at && <Chip>{t('archivedChip')}</Chip>}
                    <time
                        dateTime={note.note_date}
                        className="ps-1 text-xs text-text-muted tabular-nums @max-3xl:order-last"
                    >
                        {date(note.note_date)}
                    </time>
                </CardTrailLine>
                {hasContext && (
                    <CardTrailLine>
                        {note.committee && (
                            <span
                                className={cn(cardFact, 'max-w-36 text-accent max-md:hidden')}
                                title={committee(note.committee)}
                            >
                                <Landmark className={cardFactIcon} aria-hidden={true} />
                                <bdi className="truncate">{committee(note.committee)}</bdi>
                            </span>
                        )}
                        {note.tags.slice(0, 2).map((tag) => (
                            <span key={tag} className="contents max-sm:hidden">
                                <Chip>{tag}</Chip>
                            </span>
                        ))}
                        {/* NOTES-B09: what came out of the note, and how much of it is done. */}
                        <CardProgress done={note.done_tasks} total={tasks} label={t('taskCounts', counts)} />
                    </CardTrailLine>
                )}
            </CardTrail>
        </CardRow>
    );
}
