import type { ComponentType } from 'react';

/** What every record the framework lists has in common. */
export type Entity = { id: string };

/** What the record panel is showing, as the URL says it (EP-B01). */
export type PanelState = { panel: string | null; creating: boolean };

/** What the list is showing, as the URL says it. An empty `sort` is the module's own order. */
export type ListState = { view: string; q: string; sort: string };

/** A named slice of a module's list, as the rail and the featured strip show it. */
export type View = {
    id: string;
    label: string;
    icon?: ComponentType<{ className?: string; strokeWidth?: number }>;
    /** Shown in the strip of counts where the rail is hidden (EP-B35), lowest `featured` first. */
    featured?: number;
    tone?: 'accent' | 'danger';
    /** Set apart from the views before it by a rule. */
    separated?: boolean;
};

export type SortOption = { id: string; label: string };

/** The heading a row is listed under (EP-B14). Rows that share a key share a heading. */
export type Group = { key: string; heading: string; tone?: 'accent' | 'danger' | undefined };

/** What a module's create form is given: it collects the fields, the framework sends them. */
export type CreateApi<C> = {
    submit: (fields: C) => void;
    cancel: () => void;
    pending: boolean;
    errors: Partial<Record<string, string>>;
};

/** EP-B10: where the open record's save stands. */
export type SaveState = 'idle' | 'saving' | 'saved' | 'error' | 'conflict';

/** What every record that is edited in place carries (ADR 0095). */
export type Revised = Entity & {
    revision: number;
    updated_at: string;
    deleted_at: string | null;
    /** The delete operation that removed it, which Restore names. */
    deleted_op_id: string | null;
};

/** What a module's record is given: it reports edits, the framework saves them. */
export type RecordApi<P> = {
    /** Queues the changed fields. */
    save: (patch: P) => void;
    /** The server's error code for a field the last save was refused for. */
    errors: Partial<Record<string, string>>;
};
