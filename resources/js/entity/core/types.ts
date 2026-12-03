/** What every record the framework lists has in common. */
export type Entity = { id: string };

/** What the record panel is showing, as the URL says it (EP-B01). */
export type PanelState = { panel: string | null; creating: boolean };

/** What a module's create form is given: it collects the fields, the framework sends them. */
export type CreateApi<C> = {
    submit: (fields: C) => void;
    cancel: () => void;
    pending: boolean;
    errors: Partial<Record<string, string>>;
};
