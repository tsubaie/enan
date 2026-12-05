import type { Activity, Comment } from '@/entity/core/types';

export type TaskStatus = 'inbox' | 'next_action' | 'waiting_on' | 'someday' | 'completed';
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
    band: TaskBand | null;
    /** How far its checklist is, when it has one. */
    subtasks?: { done: number; total: number };
};

/** A task in the trash or already completed is read, not edited. */
export const isReadOnly = (task: Pick<TaskRecord, 'status' | 'deleted_at'>) =>
    task.deleted_at !== null || task.status === 'completed';

/** One line of a record's checklist (`Subtask` in src/actions/tasks/subtasks.rs). */
export type Subtask = Omit<Task, 'subtasks'> & { deleted_op_id: string | null };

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
    /** How many pins a record holds; one more takes the oldest one's place. */
    max_pinned_comments: number;
};

/** What a save may carry (`EditTask` in src/actions/tasks.rs), without the revision. */
export type TaskPatch = Partial<Pick<Task, 'title' | 'description' | 'status' | 'priority' | 'due_date'>>;

export const openStatuses: TaskStatus[] = ['inbox', 'next_action', 'waiting_on', 'someday'];

/** What the create form posts (`NewTask` in src/actions/tasks.rs). */
export type NewTask = {
    title: string;
    description: string | null;
    /** An open status; completing is its own action (TASKS-B02). */
    status: TaskStatus;
    priority: TaskPriority | null;
    due_date: string | null;
};

export const priorities: TaskPriority[] = ['low', 'medium', 'high', 'urgent'];
