import { useEffect, useRef, type ReactNode } from 'react';

import { useSheetDismiss } from '@/components/use-sheet-dismiss';
import { cn } from '@/lib/cn';

import { useEntityKeyboard, type KeyboardOptions } from './use-entity-keyboard';

type Props = {
    module?: string;
    /** What the panel shows: a record's id, `new`, or nothing. */
    panel: string | null;
    /** From 1024 px the record is a slide-over beside the list; below it, a sheet over it. */
    desktop: boolean;
    close: () => void;
    /** EP-B06: `n` opens the create form, and Esc clears a narrowed list. */
    create: () => void;
    clear: () => void;
    narrowed: boolean;
    move: KeyboardOptions['move'];
    selection?: KeyboardOptions['selection'];
    /** How many rows the list holds, so focus can return to one that has only just arrived. */
    rows: number;
    /** The views rail, shown beside the list from 1024 px (EP-B07). */
    rail?: ReactNode;
    toolbar: ReactNode;
    list: ReactNode;
    children: ReactNode;
};

// Ported from Enan's EntitySurface. EP-B26: from 1024 px the record is a slide-over, fixed against
// the window, so the list keeps the width it had and no row moves when one is opened. At every
// width the page behind it takes no press: the backdrop does, and closes the record (EP-B43).
export function EntitySurface({ module, panel, desktop, close, rows, rail, toolbar, list, children, ...keys }: Props) {
    const root = useRef<HTMLElement>(null);

    const sheet = useRef<HTMLElement>(null);

    useRowFocus(root, panel, rows);
    useEntityKeyboard(root, { panel: panel !== null, close, ...keys });
    useSheetDismiss(sheet, { key: panel, phone: !desktop, close });

    return (
        <section data-module={module} ref={root} className={cn('entity-page min-w-0', panel && 'entity-page-open')}>
            <div className="entity-workspace flex min-h-0 flex-1 overflow-hidden min-[32rem]:ps-6 lg:gap-6">
                {rail && (
                    <aside className="entity-rail my-4 hidden w-[208px] shrink-0 overflow-y-auto rounded-2xl border bg-bg/50 p-2 lg:block">
                        {rail}
                    </aside>
                )}
                <div data-entity-list={true} scroll-region="" className="@container min-w-0 flex-1 overflow-y-auto">
                    {toolbar}
                    {list}
                </div>
                {panel && (
                    // The record's own close button is the named way out; this is the target around it.
                    <button
                        type="button"
                        tabIndex={-1}
                        aria-hidden={true}
                        className="entity-backdrop fixed inset-0 z-[39] cursor-default lg:z-[29]"
                        onClick={close}
                    />
                )}
                {panel && (
                    <aside
                        ref={sheet}
                        key={panel}
                        className="entity-detail flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-auto *:shrink-0 overscroll-contain bg-surface lg:fixed lg:inset-y-3 lg:end-3 lg:z-30 lg:w-[clamp(480px,46%,880px)] lg:rounded-[22px] lg:border lg:[box-shadow:var(--shadow-slideover)]"
                    >
                        {children}
                    </aside>
                )}
            </div>
        </section>
    );
}

// EP-B17: when the panel closes, focus returns to the row it was opened from. Going back in
// history mounts the page afresh, so the row to return to is remembered outside the component. A
// record that was just created has no row until the list reloads, so the effect waits for it.
// EP-B05: a record that was deleted has no row to return to, so focus goes to the one after it.
let lastOpened: { id: string; neighbour: string | null } | null = null;

function useRowFocus(root: { current: HTMLElement | null }, panel: string | null, rows: number) {
    useEffect(() => {
        const find = (id: string | null) =>
            id ? root.current?.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(id)}"]`) : null;

        if (panel) {
            const all = [...(root.current?.querySelectorAll<HTMLElement>('[data-row-id]') ?? [])];
            const index = all.findIndex((row) => row.dataset.rowId === panel);
            const neighbour = index === -1 ? null : (all[index + 1] ?? all[index - 1])?.dataset.rowId;

            // The neighbour is kept from the last time the row was on screen.
            lastOpened = {
                id: panel,
                neighbour: neighbour ?? (lastOpened?.id === panel ? lastOpened.neighbour : null),
            };

            return;
        }

        if (!lastOpened) {
            return;
        }

        const row = find(lastOpened.id);
        const lost = document.activeElement === document.body;

        if (row) {
            if (lost) {
                row.focus({ preventScroll: true });
            }

            // The row may still be on its way out; the next change to the list settles it.
            return;
        }

        if (lost) {
            find(lastOpened.neighbour)?.focus({ preventScroll: true });
        }

        // The reader has moved on once focus is somewhere of their choosing...
        if (document.activeElement !== document.body) {
            lastOpened = null;
        }
    }, [root, panel, rows]);
}
