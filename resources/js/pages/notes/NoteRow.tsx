import { useTranslations } from 'use-intl';

import { CardBody, CardTitle, Chip } from '@/entity/core/Card';

import { useNoteDate } from './date-label';
import type { Note } from './types';

// Ported from Enan's NoteRow (NOTES-B02): the title, then a small trailing cluster of the type, an
// Archived mark, and the date in words. Tags stay in the record and the filters.
export function NoteRow({ note, today }: { note: Note; today: string }) {
    const t = useTranslations('notes');
    const date = useNoteDate(today);

    return (
        <span className="flex min-w-0 flex-1 items-center gap-3 max-sm:flex-wrap">
            <CardBody>
                <CardTitle>{note.title}</CardTitle>
            </CardBody>
            <span className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                {note.note_type && <Chip>{t(note.note_type)}</Chip>}
                {note.archived_at && <Chip>{t('archivedChip')}</Chip>}
                <time dateTime={note.note_date} className="px-1 text-xs text-text-muted tabular-nums">
                    {date(note.note_date)}
                </time>
            </span>
        </span>
    );
}
