/** ADMIN-B07: a workspace setting as its editor shows it. */
export type Setting = { key: string; value: unknown; default: unknown };

export function settingOf(settings: Setting[], key: string): Setting {
    const found = settings.find((setting) => setting.key === key);

    if (!found) {
        throw new Error(`Setting ${key} is not in the registry`);
    }

    return found;
}

/** The panel every Administration list sits in. */
export const panel =
    'entity-glass glass-static divide-y divide-text/[0.06] overflow-hidden rounded-2xl border border-border/60 bg-bg/50';
/** The small rounded action beside a row. */
export const chipLink =
    'inline-flex h-7 shrink-0 items-center gap-1.5 rounded-full bg-text/[0.07] px-3 text-xs font-medium text-text-muted ring-1 ring-text/[0.08] ring-inset transition-colors hover:bg-text/[0.12] hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none';
