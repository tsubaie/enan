import { useTranslations } from 'use-intl';

import type { Column } from '@/entity/core/types';

import { CommitteeChip } from '@/pages/committees/CommitteePicker';

import { useNoteDate } from './date-label';
import type { Note } from './types';

export function useNoteColumns(today: string): Column<Note>[] {
    const t = useTranslations('notes');
    const date = useNoteDate(today);

    return [
        {
            key: 'title',
            head: t('title'),
            primary: true,
            sort: 'title',
            cell: (note) => <bdi className="truncate font-medium">{note.title}</bdi>,
        },
        { key: 'type', head: t('type'), cell: (note) => note.note_type && t(note.note_type) },
        {
            key: 'committee',
            head: t('committeeColumn'),
            cell: (note) => note.committee && <CommitteeChip committee={note.committee} />,
        },
        { key: 'date', head: t('date'), cell: (note) => <time dateTime={note.note_date}>{date(note.note_date)}</time> },
    ];
}
