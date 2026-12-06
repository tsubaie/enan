import {
    Archive,
    Briefcase,
    Building2,
    CalendarDays,
    Landmark,
    NotebookPen,
    StickyNote,
    Trash2,
    User,
    Users,
    type LucideIcon,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Facet, Group, SortOption, View } from '@/entity/core/types';

import { useCommitteeFacet } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { noteTypes, type Note, type NoteType } from './types';

export const typeIcons: Record<NoteType, LucideIcon> = {
    board_meeting: Landmark,
    executive_meeting: Briefcase,
    sector_meeting: Building2,
    one_on_one: Users,
    personal: User,
    other: StickyNote,
};

/** NOTES-B02, grouped by Overview → By type → Archive. */
export function useNoteViews(): View[] {
    const t = useTranslations('notes');
    const overview = t('sectionOverview');
    const byType = t('sectionTypes');
    const archive = t('sectionArchive');

    return [
        { id: 'all', label: t('all'), icon: NotebookPen, section: overview },
        { id: 'this_week', label: t('this_week'), icon: CalendarDays, section: overview },
        ...noteTypes.map((type) => ({ id: type, label: t(type), icon: typeIcons[type], section: byType })),
        { id: 'archived', label: t('archived'), icon: Archive, section: archive },
        { id: 'trash', label: t('trash'), icon: Trash2, section: archive },
    ];
}

/** NOTES-B05. */
export function useNoteSorts(): SortOption[] {
    const t = useTranslations('notes');

    return [
        { id: '', label: t('default') },
        { id: 'title', label: t('title') },
        { id: 'created_at', label: t('created_at') },
    ];
}

/** NOTES-B03: the list narrows by one type, by one tag out of the ones in use, and by one person taking part. */
export function useNoteFacets(
    tags: string[],
    people: { id: string; full_name: string }[],
    committees: CommitteeChoice[],
): Facet[] {
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const committee = useCommitteeFacet(committees);
    const all = { value: '', label: common('all') };

    return [
        {
            key: 'note_type',
            label: t('type'),
            options: [all, ...noteTypes.map((type) => ({ value: type, label: t(type) }))],
        },
        { key: 'tag', label: t('tags'), options: [all, ...tags.map((tag) => ({ value: tag, label: tag }))] },
        {
            key: 'person',
            label: t('participants'),
            options: [all, ...people.map((person) => ({ value: person.id, label: person.full_name }))],
        },
        committee,
    ];
}

/** NOTES-B06: grouped by how long ago, except in the trash. */
export function useNoteGroup(view: string): (note: Note) => Group | null {
    const t = useTranslations('notes');

    return (note) =>
        view === 'trash'
            ? null
            : { key: note.band, heading: t(note.band), tone: note.band === 'today' ? 'accent' : undefined };
}
