import { AtSign, FileDown, Landmark, ListTodo, NotebookPen } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import type { AppliedFilters } from '@/entity/adapter/useListState';
import { AppShell } from '@/layouts/AppShell';

import type { CommitteeChoice } from '@/pages/committees/types';

import { useNoteBulkActions } from './bulk';
import { useNoteColumns } from './columns';
import { CreateNote } from './CreateNote';
import { NoteArchiveItem, NoteDetail } from './NoteDetail';
import { NoteRow } from './NoteRow';
import type { Note, NotePatch, NotePerson, NoteRecord } from './types';
import { useNoteFacets, useNoteGroup, useNoteSorts, useNoteViews } from './views';

type Props = {
    notes: { data: Note[]; per_page: number };
    /** How many notes each view holds under the current search and facets (NOTES-B02). */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: NoteRecord | null;
    /** NOTES-B13: the tags in use on notes not in the trash, most used first. */
    tags: { tag: string; count: number }[];
    /** NOTES-B08: everyone a note can mention. */
    people: NotePerson[];
    /** The active committees, and the one the list is narrowed to. */
    committees: CommitteeChoice[];
    /** TASKS-B22: the tasks a note can take (loaded on demand when the attach menu opens). */
    attachable_tasks?: { id: string; title: string }[];
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
};

export default function Index({
    notes,
    counts,
    filters,
    detail,
    tags,
    people,
    committees,
    attachable_tasks,
    today,
}: Props) {
    const t = useTranslations();
    const names = tags.map((row) => row.tag);
    const views = useNoteViews();
    const sorts = useNoteSorts();
    const facets = useNoteFacets(names, people, committees);
    const group = useNoteGroup(filters.view);
    const columns = useNoteColumns(today);
    const bulkActions = useNoteBulkActions();
    const trash = filters.view === 'trash';

    return (
        <EntityPage<Note, NoteRecord, NotePatch>
            module="notes"
            empty={{
                icon: NotebookPen,
                around: [AtSign, ListTodo, Landmark, FileDown],
                title: t('notes.emptyTitle'),
                description: t('notes.emptyDescription'),
                action: t('notes.createLabel'),
            }}
            title={t('common.notes')}
            listProp="notes"
            items={notes.data}
            detail={detail}
            views={views}
            counts={counts}
            filters={filters}
            sorts={sorts}
            facets={facets}
            searchLabel={t('notes.searchList')}
            group={group}
            storeUrl="/notes"
            deletedMessage={t('notes.deletedToast')}
            name={(note) => note.title}
            row={(note) => <NoteRow note={note} today={today} />}
            columns={columns}
            pageSize={notes.per_page}
            // What is already in the trash has nowhere further to go.
            bulkRemove={trash ? undefined : { url: '/notes/deletions', message: t('notes.deletedManyToast') }}
            bulkActions={trash ? [] : bulkActions}
            readOnly={(note) => note.deleted_at !== null}
            record={(note, api) => (
                <NoteDetail
                    note={note}
                    today={today}
                    tags={names}
                    people={people}
                    committees={committees}
                    attachable={attachable_tasks}
                    api={api}
                />
            )}
            recordMenu={(note, api) => <NoteArchiveItem note={note} api={api} />}
            createForm={(api) => (
                // COMM-B03: a note started from a committee, or from the list narrowed to one, starts in it.
                <CreateNote api={api} today={today} committees={committees} committee={filters.committee ?? ''} />
            )}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
