import { useEffect, useRef, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

import { insidePopup, pressedAway } from './pointer-away';

type Props = {
    /** What the panel shows: a record's id, `new`, or nothing. */
    panel: string | null;
    /** From 1024 px the record is a slide-over beside the list; below it, a sheet over it. */
    desktop: boolean;
    close: () => void;
    /** How many rows the list holds, so focus can return to one that has only just arrived. */
    rows: number;
    /** The views rail, shown beside the list from 1024 px (EP-B07). */
    rail?: ReactNode;
    toolbar: ReactNode;
    list: ReactNode;
    children: ReactNode;
};

// Ported from Enan's EntitySurface. EP-B26: from 1024 px the record is a slide-over, fixed against
// the window, so the list keeps the width it had and no row moves when one is opened. It is not
// modal: nothing behind it is inert. Below 1024 px it is a sheet over the dimmed list (EP-B08).
export function EntitySurface({ panel, desktop, close, rows, rail, toolbar, list, children }: Props) {
    const root = useRef<HTMLElement>(null);

    useRowFocus(root, panel, rows);
    useDismiss(root, { open: panel !== null, desktop, close });

    return (
        <section ref={root} className={cn('entity-page min-w-0', panel && 'entity-page-open')}>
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
                {panel &&
                    (desktop ? (
                        <div aria-hidden={true} className="entity-backdrop pointer-events-none fixed inset-0 z-[29]" />
                    ) : (
                        // The sheet's own close button is the named way out; this is the tap target around it.
                        <button
                            type="button"
                            tabIndex={-1}
                            aria-hidden={true}
                            className="entity-backdrop fixed inset-0 z-[39] cursor-default"
                            onClick={close}
                        />
                    ))}
                {panel && (
                    <aside
                        key={panel}
                        className="entity-detail min-w-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain bg-surface lg:fixed lg:inset-y-2 lg:end-2 lg:z-30 lg:w-[clamp(480px,46%,880px)] lg:rounded-[20px] lg:border lg:[box-shadow:var(--shadow-slideover)]"
                    >
                        {children}
                    </aside>
                )}
            </div>
        </section>
    );
}

// Esc closes the record wherever focus is, and from 1024 px so does a press on the page outside
// it (EP-B43). Below that the dimmed page above the sheet is the tap target. An open popup, such as
// a dropdown or the date picker, takes Esc first.
function useDismiss(
    root: { current: HTMLElement | null },
    options: { open: boolean; desktop: boolean; close: () => void },
) {
    const latest = useRef(options);

    useEffect(() => {
        latest.current = options;
    });

    useEffect(() => {
        if (!options.open) {
            return;
        }

        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented || insidePopup(event.target)) {
                return;
            }

            // Esc leaves the text first, which commits it, and closes the record the next time.
            if (event.target instanceof HTMLElement && event.target.matches('input, textarea')) {
                event.target.blur();

                return;
            }

            latest.current.close();
        };
        const press = (event: PointerEvent) => {
            if (latest.current.desktop && event.button === 0 && pressedAway(root.current, event.target)) {
                latest.current.close();
            }
        };

        document.addEventListener('keydown', key);
        document.addEventListener('pointerdown', press, true);

        return () => {
            document.removeEventListener('keydown', key);
            document.removeEventListener('pointerdown', press, true);
        };
    }, [root, options.open]);
}

// EP-B17: when the panel closes, focus returns to the row it was opened from. Going back in
// history mounts the page afresh, so the row to return to is remembered outside the component. A
// record that was just created has no row until the list reloads, so the effect waits for it.
let lastOpened: string | null = null;

function useRowFocus(root: { current: HTMLElement | null }, panel: string | null, rows: number) {
    useEffect(() => {
        if (panel) {
            lastOpened = panel;

            return;
        }

        if (!lastOpened) {
            return;
        }

        const row = root.current?.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(lastOpened)}"]`);

        if (row) {
            row.focus({ preventScroll: true });
        }

        // The reader has moved on once focus is somewhere of their choosing...
        if (row || document.activeElement !== document.body) {
            lastOpened = null;
        }
    }, [root, panel, rows]);
}
