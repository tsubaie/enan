import type { AuditChanges } from '@/components/AuditDiff';
import type { ComponentType, ReactNode } from 'react';

/** What every record the framework lists has in common. */
export type Entity = { id: string };

/** What the record panel is showing, as the URL says it (EP-B01). */
export type PanelState = { panel: string | null; creating: boolean };

/** What the list is showing, as the URL says it. An empty `sort` is the module's own order. */
export type ListState = { view: string; q: string; sort: string; facets: Record<string, string> };

/** A change to the list: any of its keys, and any facet by its own key. */
export type ListPatch = Partial<Omit<ListState, 'facets'>> & { facets?: Record<string, string> };

/**
 * EP-B42: one URL key the list is narrowed by. Most are a choice from a fixed list, whose first
 * option is the empty value; a date facet is one calendar day.
 */
export type Facet = { key: string; label: string } & (
    | { kind?: 'choice'; options: { value: string; label: string }[] }
    | { kind: 'date'; today: string }
);

/** A named slice of a module's list, as the rail and the featured strip show it. */
export type View = {
    id: string;
    label: string;
    icon?: ComponentType<{ className?: string; strokeWidth?: number }>;
    /** Optional section heading rendered once before the first view in the group. */
    section?: string;
    /** Subtle status tint (e.g. Overdue when count > 0). */
    tone?: 'danger';
    /** Set apart from the views before it by a rule. */
    separated?: boolean;
};

export type SortOption = { id: string; label: string };

/** The heading a row is listed under (EP-B14). Rows that share a key share a heading. */
export type Group = { key: string; heading: string; tone?: 'accent' | 'danger' | undefined };

/** What a module's create form is given: where it posts, and the way out. */
export type CreateApi = { action: string; cancel: () => void };

/** EP-B10: where the open record's save stands. */
export type SaveState = 'idle' | 'saving' | 'saved' | 'error' | 'conflict';

/** What every record that is edited in place carries (ADR 0095). */
/** One thing done to a record: the audit log's `kind.verb`, who did it, and when. */
/** EP-B53: a comment on a record. The author is null once that member is gone. */
export type Comment = {
    id: string;
    author: { id: string; name: string } | null;
    body: string;
    created_at: string;
    /** Pinned comments lead the list. */
    pinned: boolean;
    /** How many members gave it a thumbs-up, and whether the reader is one of them. */
    likes: number;
    liked: boolean;
    /** EP-B55: the reader wrote it, or is an administrator. */
    can_delete: boolean;
};

/** `about` names the part of the record the entry is about, such as a subtask. */
export type Activity = {
    action: string;
    actor: string | null;
    at: string;
    about?: string | null;
    changes?: AuditChanges | null;
};

export type Revised = Entity & {
    revision: number;
    created_at?: string;
    updated_at: string;
    /** EP-B49: the record's history, newest first. */
    activity?: Activity[];
    deleted_at: string | null;
    /** The delete operation that removed it, which Restore names. */
    deleted_op_id: string | null;
    can_edit?: boolean;
    can_delete?: boolean;
};

/** What a module's record is given: it reports edits, the framework saves them. */
export type RecordApi<P> = {
    /** Queues the changed fields. */
    save: (patch: P) => void;
    /** The server's error code for a field the last save was refused for. */
    errors: Partial<Record<string, string>>;
    /** Closes the record once its saves have settled. */
    close: () => void;
    /** Runs once the record's saves have settled, so what it asks the server for is what is on screen. */
    settled: (action: () => void) => void;
    /** The newest revision known to the save queue (already up to date before React re-renders). */
    revision: () => number;
};

/** EP-B29: one column of a module's table layout. */
export type Column<T> = {
    key: string;
    head: string;
    /** The column that names the record: its cell is the row header and opens the record. */
    primary?: boolean;
    /** Set at the end edge with tabular figures. */
    numeric?: boolean;
    /** EP-B31: the sort this column's header orders by. */
    sort?: string;
    cell: (item: T) => ReactNode;
};

/** Which rows are selected, and how a row joins or leaves them. */
export type Selection = { selected: string[]; toggle: (id: string, on?: boolean) => void };

/** Something the bulk bar can do to the selected rows. */
export type BulkAction<T> = {
    id: string;
    label: string;
    enabled?: (items: T[]) => boolean;
    /** Runs at once, or after `confirm` when that is set. */
    run?: (items: T[]) => Promise<void>;
    /** EP-B21: asked in the framework's small dialog before `run`. */
    confirm?: { title: string; description: string };
    /** An action with a dialog of its own. `finish` says whether to clear the selection, and whether it failed. */
    render?: (items: T[], finish: (clear: boolean, failed?: boolean) => void) => ReactNode;
};
