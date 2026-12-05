import type { Activity } from '@/entity/core/types';

export type NoteType = 'board_meeting' | 'executive_meeting' | 'sector_meeting' | 'one_on_one' | 'personal' | 'other';

/** NOTES-B06: where a note sits in the list, by how long ago it was. */
export type NoteBand = 'upcoming' | 'today' | 'week' | 'month' | 'earlier';

/** A note as a list row shows it (`NoteRow` in src/actions/notes.rs). */
export type Note = {
    id: string;
    revision: number;
    title: string;
    note_type: NoteType | null;
    /** `YYYY-MM-DD`. */
    note_date: string;
    band: NoteBand;
    tags: string[];
    archived_at: string | null;
};

/** A note as its record shows it (`NoteDetail` in src/actions/notes.rs). */
export type NoteRecord = Note & {
    /** Markdown, as it was written. */
    content: string | null;
    /** The content as HTML the server made safe to show (NOTES-B07). */
    content_html: string;
    created_at: string;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
    activity: Activity[];
};

/** What a save may carry (`EditNote` in src/actions/notes.rs), without the revision. */
export type NotePatch = Partial<Pick<NoteRecord, 'title' | 'content' | 'note_type' | 'note_date' | 'tags'>>;

export const noteTypes: NoteType[] = [
    'board_meeting',
    'executive_meeting',
    'sector_meeting',
    'one_on_one',
    'personal',
    'other',
];

/** NOTES-I03. */
export const NOTE_TAG_LIMIT = 10;
