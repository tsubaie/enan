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
