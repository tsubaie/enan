/** ADMIN-B07: a workspace setting as its editor shows it. */
export type Setting = { key: string; value: unknown; default: unknown; saved: boolean };

export function settingOf(settings: Setting[], key: string): Setting {
    const found = settings.find((setting) => setting.key === key);

    if (!found) {
        throw new Error(`Setting ${key} is not in the registry`);
    }

    return found;
}

/** ADMIN-B24: the AI connection: where the key comes from, never the key. */
export type Ai = {
    source: 'saved' | 'environment' | 'none';
    connection: { state: 'untested' | 'ok' | 'failed'; checked_at: string | null; error: string | null };
};

/** The panel every Administration list sits in. */
export const panel = 'divide-y divide-border/70 overflow-hidden rounded-xl border bg-bg/50';
/** The small rounded action beside a row. */
export const chipLink =
    'inline-flex h-7 shrink-0 items-center gap-1.5 rounded-full bg-secondary px-3 text-xs font-light text-secondary-foreground transition-colors hover:bg-secondary/80 focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none';
