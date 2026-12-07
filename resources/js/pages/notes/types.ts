import type { Activity } from '@/entity/core/types';
import type { CommitteeChoice } from '@/pages/committees/types';
import type { TaskStatus } from '@/pages/tasks/types';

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
    /** The committee it belongs to. One that is archived or in the trash is still named (COMM-I03). */
    committee?: CommitteeChoice | null;
    /** NOTES-B09: the tasks that came out of the note. */
    open_tasks: number;
    done_tasks: number;
};

/** Someone a note mentions or can mention (`Assignee` in src/actions/people.rs). */
export type NotePerson = { id: string; full_name: string; color_hue: number | null; initials: string | null };

/** A task as the note it came out of lists it (`NoteTask` in src/actions/notes/tasks.rs). */
export type NoteTask = { id: string; revision: number; title: string; status: TaskStatus };

/** A note as its record shows it (`NoteDetail` in src/actions/notes.rs). */
export type NoteRecord = Note & {
    /** Markdown, as it was written. */
    content: string | null;
    /** The content as HTML the server made safe to show (NOTES-B07). */
    content_html: string;
    /** NOTES-B08: the people the content mentions. */
    participants: NotePerson[];
    tasks: NoteTask[];
    created_at: string;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
    activity: Activity[];
    can_edit?: boolean;
    can_delete?: boolean;
};

/** What a save may carry (`EditNote` in src/actions/notes.rs), without the revision. */
export type NotePatch = Partial<Pick<NoteRecord, 'title' | 'content' | 'note_type' | 'note_date' | 'tags'>> & {
    committee_id?: string | null;
};

export const noteTypes: NoteType[] = [
    'board_meeting',
    'executive_meeting',
    'sector_meeting',
    'one_on_one',
    'personal',
    'other',
];
