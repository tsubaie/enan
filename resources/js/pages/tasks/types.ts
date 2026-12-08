import type { Activity, Comment } from '@/entity/core/types';
import type { CommitteeChoice } from '@/pages/committees/types';

export type TaskStatus = 'inbox' | 'next_action' | 'waiting_on' | 'someday' | 'completed' | 'closed';
export type TaskPriority = 'low' | 'medium' | 'high' | 'urgent';
export type TaskBand = 'overdue' | 'today' | 'week' | 'later' | 'nodate';

/** A task as a list row shows it (`TaskRow` in src/actions/tasks.rs). */
export type Task = {
    id: string;
    /** What a write from the row names (ADR 0095). */
    revision: number;
    title: string;
    description: string | null;
    status: TaskStatus;
    priority: TaskPriority | null;
    /** A calendar day, `YYYY-MM-DD`. */
    due_date: string | null;
    /** Calendar day the snooze ends (`YYYY-MM-DD`), while snoozed. */
    snoozed_until?: string | null;
    band: TaskBand | null;
    /** Who it is given to (TASKS-B10). A person in the trash still owns it (PEOPLE-I05). */
    owner: {
        id: string;
        name: string;
        full_name: string;
        color_hue: number | null;
        initials: string | null;
        deleted: boolean;
    } | null;
    /** The committee it belongs to. One that is archived or in the trash is still named (COMM-I03). */
    committee?: CommitteeChoice | null;
    /** TASKS-B22: the note the task came out of. A note in the trash is still named (NOTES-I06). */
    source_note?: { id: string; title: string; deleted: boolean } | null;
    /** How far its checklist is, when it has one. */
    subtasks?: { done: number; total: number };
    /** True when the viewer only owns a subtask inside this parent; parent metadata is redacted. */
    subtask_only?: boolean;
};

/**
 * How far a row's checklist is. A save writes the record into its row, and the record's `subtasks`
 * is the checklist itself, so until the list reloads a row may hold that array instead.
 */
export const progressOf = (task: Pick<Task, 'subtasks'>) =>
    task.subtasks && !Array.isArray(task.subtasks) ? task.subtasks : undefined;

/** A task in the trash or already completed/closed is read, not edited. */
export const isReadOnly = (task: Pick<TaskRecord, 'status' | 'deleted_at'>) =>
    task.deleted_at !== null || task.status === 'completed' || task.status === 'closed';

/** One line of a record's checklist (`Subtask` in src/actions/tasks/subtasks.rs). */
export type Subtask = Omit<Task, 'subtasks'> & {
    deleted_op_id: string | null;
    can_edit?: boolean;
    can_delete?: boolean;
};

/** A task as its record shows it (`TaskDetail` in src/actions/tasks.rs). */
export type TaskRecord = Omit<Task, 'subtasks'> & {
    /** Its checklist, in order; for a task in the trash, the subtasks that went with it. */
    subtasks: Subtask[];
    /** Subtasks trashed on their own. */
    deleted_subtasks: Subtask[];
    created_at: string;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
    activity: Activity[];
    /** Newest first. */
    comments: Comment[];
    /** The server's policy, which also refuses the post itself. */
    can_comment: boolean;
    can_edit?: boolean;
    can_delete?: boolean;
    /** How many pins a record holds; one more takes the oldest one's place. */
    max_pinned_comments: number;
};

/** What a save may carry (`EditTask` in src/actions/tasks.rs), without the revision. */
export type TaskPatch = Partial<Pick<Task, 'title' | 'description' | 'status' | 'priority' | 'due_date'>> & {
    owner_id?: string | null;
    committee_id?: string | null;
};

/** Someone a task can be given to (`Assignee` in src/actions/people.rs). */
export type Assignee = {
    id: string;
    name: string;
    /** PEOPLE-B15: what their mark is drawn from. */
    full_name: string;
    color_hue: number | null;
    initials: string | null;
};

export const openStatuses: TaskStatus[] = ['inbox', 'next_action', 'waiting_on', 'someday'];

/** What the create form posts (`NewTask` in src/actions/tasks.rs). */
export type NewTask = {
    title: string;
    description: string | null;
    /** An open status; completing is its own action (TASKS-B02). */
    status: TaskStatus;
    priority: TaskPriority | null;
    due_date: string | null;
    owner_id: string | null;
    committee_id: string | null;
};

export const priorities: TaskPriority[] = ['low', 'medium', 'high', 'urgent'];
