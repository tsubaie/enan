// Keep editable lines, linked tasks and read-only navigation visually aligned.
export const checklist = {
    surface:
        'record-box task-checklist grid min-w-0 divide-y divide-border overflow-hidden rounded-2xl border bg-surface',
    lines: 'record-lines grid min-w-0 divide-y divide-text/[0.06]',
    row: 'flex min-h-13 min-w-0 items-center gap-1 px-1.5 py-1 text-sm font-normal',
    add: 'record-line-new flex min-h-11 min-w-0 items-center gap-1 px-1.5 py-1',
    input: 'plaintext h-8 min-w-0 flex-1 border-transparent bg-transparent px-2 text-sm font-normal dark:bg-transparent',
    due: 'shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-medium',
};

export const duePill = {
    danger: 'bg-danger/12 text-danger',
    accent: 'bg-accent/14 text-accent',
    muted: 'bg-text/[0.06] text-text-muted',
};
