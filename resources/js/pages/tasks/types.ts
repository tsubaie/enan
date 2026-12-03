export type TaskStatus = 'inbox' | 'next_action' | 'waiting_on' | 'someday' | 'completed';
export type TaskPriority = 'low' | 'medium' | 'high' | 'urgent';
export type TaskBand = 'overdue' | 'today' | 'week' | 'later' | 'nodate';

/** A task as a list row shows it (`TaskRow` in src/services/tasks.rs). */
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
};

/** A task as its record shows it (`TaskDetail` in src/services/tasks.rs). */
export type TaskRecord = Task & {
    created_at: string;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
};

/** What a save may carry (`EditTask` in src/services/tasks.rs), without the revision. */
export type TaskPatch = Partial<Pick<Task, 'title' | 'description' | 'status' | 'priority' | 'due_date'>>;

export const openStatuses: TaskStatus[] = ['inbox', 'next_action', 'waiting_on', 'someday'];

/** What the create form posts (`NewTask` in src/services/tasks.rs). */
export type NewTask = {
    title: string;
    description: string | null;
    priority: TaskPriority | null;
    due_date: string | null;
};

export const priorities: TaskPriority[] = ['low', 'medium', 'high', 'urgent'];
