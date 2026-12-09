import type { Activity, Comment } from '@/entity/core/types';
import type { TaskBand } from '@/pages/tasks/types';

export type PersonKind = 'internal' | 'external';

/** A person as a list row shows them (`PersonRow` in src/actions/people.rs). */
export type Person = {
    id: string;
    revision: number;
    full_name: string;
    display_name: string | null;
    honorific: string | null;
    organization: string | null;
    role_title: string | null;
    kind: PersonKind;
    email: string | null;
    phone: string | null;
    tags: string[];
    /** PEOPLE-I03: whether a task can be given to them. */
    is_assignable: boolean;
    /** PEOPLE-B15: the hue chosen for their mark, or null while it follows their name. */
    color_hue: number | null;
    /** PEOPLE-B15: the letters typed for their mark, or null while they follow their name. */
    initials: string | null;
    /** PEOPLE-B02: the live tasks they own that are not completed, and how many of those are late. */
    open_tasks: number;
    late_tasks: number;
    /** NOTES-B15: the live notes that mention them. */
    note_count: number;
};

/** A person as their record shows them (`PersonDetail` in src/actions/people.rs). */
export type PersonRecord = Person & {
    notes: string | null;
    /** The first few open tasks and subtasks they own, the most pressing first. */
    /** `parent` is set on a subtask: the task whose checklist it is on, where it is opened. */
    completed_tasks: number;
    tasks: {
        id: string;
        title: string;
        due_date: string | null;
        band: TaskBand | null;
        parent: { id: string; title: string } | null;
    }[];
    /** NOTES-B15: the latest notes that mention them. */
    recent_notes: { id: string; title: string; note_date: string }[];
    created_at: string;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
    activity: Activity[];
    comments: Comment[];
    can_comment: boolean;
    can_edit?: boolean;
    can_delete?: boolean;
    max_pinned_comments: number;
    /** ADMIN-B06: linked workspace account, shown only to administrators. */
    account: { id: string; email: string; role: 'admin' | 'member'; is_active: boolean } | null;
    /** ADMIN-B06: whether the viewer may grant workspace access to this person. */
    can_grant_access: boolean;
};

/** What a save may carry (`EditPerson` in src/actions/people.rs), without the revision. */
export type PersonPatch = Partial<
    Pick<
        PersonRecord,
        | 'full_name'
        | 'display_name'
        | 'honorific'
        | 'organization'
        | 'role_title'
        | 'kind'
        | 'color_hue'
        | 'initials'
        | 'email'
        | 'phone'
        | 'notes'
        | 'tags'
        | 'is_assignable'
    >
>;

export const kinds: PersonKind[] = ['internal', 'external'];
