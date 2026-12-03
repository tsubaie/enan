import { useEffect, useRef, type RefObject } from 'react';

import { insidePopup } from './pointer-away';

export type KeyboardOptions = {
    /** A record or the create form is open. */
    panel: boolean;
    /** The view or the search narrows the list, so Esc has something to clear. */
    narrowed: boolean;
    close: () => void;
    clear: () => void;
    create: () => void;
    /** With a record open, `j` and `k` step to the record after or before it (EP-B13). */
    move: (step: 1 | -1) => void;
    /** Present where the module has a bulk action for selected rows to take. */
    selection?:
        | {
              selecting: boolean;
              count: number;
              toggle: (id: string) => void;
              extend: (from: string, to: string) => void;
              clear: () => void;
          }
        | undefined;
};

type Action =
    | 'close'
    | 'clear'
    | 'clear-selection'
    | 'leave-field'
    | 'create'
    | 'next'
    | 'previous'
    | 'next-record'
    | 'previous-record'
    | 'select'
    | 'extend-next'
    | 'extend-previous'
    | 'bulk';

type State = {
    panel: boolean;
    narrowed: boolean;
    inside: boolean;
    /** Rows can be selected, rows are showing their checkboxes, and how many are ticked. */
    selectable?: boolean;
    selecting?: boolean;
    selected?: number;
};

const FIELDS = 'input, textarea, select, [contenteditable=true], [role=combobox]';

/** What a key asks the surface for, or nothing when the key is not its to handle (EP-B06). */
export function keyAction(
    event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'defaultPrevented' | 'target'> & {
        shiftKey?: boolean;
    },
    state: State,
): Action | null {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || insidePopup(event.target)) {
        return null;
    }

    const target = event.target instanceof Element ? event.target : null;

    if (event.key === 'Escape') {
        // An open picker closes itself first.
        if (target?.getAttribute('aria-expanded') === 'true') {
            return null;
        }

        // Esc leaves the text first, which commits it, and acts on the surface the next time.
        if (target?.matches('input, textarea')) {
            return 'leave-field';
        }

        if (state.panel) {
            return 'close';
        }

        // With nothing open, Esc clears the list only from inside it, never from elsewhere on the page.
        if (state.narrowed && state.inside) {
            return 'clear';
        }

        return state.selecting && state.inside ? 'clear-selection' : null;
    }

    if (target?.closest(FIELDS)) {
        return null;
    }

    if (event.key === 'n') {
        return 'create';
    }

    if (state.panel) {
        // The arrows stay with the record, which scrolls.
        return event.key === 'j' ? 'next-record' : event.key === 'k' ? 'previous-record' : null;
    }

    const step =
        event.key === 'ArrowDown' || event.key === 'j' ? 1 : event.key === 'ArrowUp' || event.key === 'k' ? -1 : 0;

    if (step !== 0) {
        if (event.shiftKey && state.selectable && event.key.startsWith('Arrow')) {
            return step === 1 ? 'extend-next' : 'extend-previous';
        }

        return step === 1 ? 'next' : 'previous';
    }

    if (event.key === 'x' && state.selectable) {
        return 'select';
    }

    return event.key === 'a' && (state.selected ?? 0) > 0 ? 'bulk' : null;
}

const focusedRow = () =>
    document.activeElement instanceof HTMLElement ? (document.activeElement.dataset.rowId ?? null) : null;

/** Moves focus one row and says which row it left and which it reached. */
function focusRow(root: HTMLElement, step: number) {
    const rows = [...root.querySelectorAll<HTMLElement>('[data-row-id]')];
    const index = rows.findIndex((row) => row === document.activeElement);
    // From nowhere, either key lands on the first row.
    const next = rows[index === -1 ? 0 : Math.max(0, Math.min(rows.length - 1, index + step))];

    next?.focus();

    return { from: rows[index]?.dataset.rowId ?? null, to: next?.dataset.rowId ?? null };
}

// Ported from Enan's useEntityKeyboard. The listener is on the document, because opening a record
// takes focus off its row before the panel exists to receive it, and Esc has to work from there.
export function useEntityKeyboard(root: RefObject<HTMLElement | null>, options: KeyboardOptions) {
    const latest = useRef(options);

    useEffect(() => {
        latest.current = options;
    });

    useEffect(() => {
        const key = (event: KeyboardEvent) => {
            const surface = root.current;
            const { panel, narrowed, close, clear, create, move, selection } = latest.current;

            if (!surface) {
                return;
            }

            // With focus nowhere (the body), the list is what the reader is looking at.
            const inside =
                event.target === document.body || (event.target instanceof Node && surface.contains(event.target));
            const action = keyAction(event, {
                panel,
                narrowed,
                inside,
                selectable: selection !== undefined,
                selecting: selection?.selecting ?? false,
                selected: selection?.count ?? 0,
            });

            if (!action) {
                return;
            }

            event.preventDefault();

            if (action === 'leave-field') {
                (event.target as HTMLElement).blur();
            } else if (action === 'close') {
                close();
            } else if (action === 'clear') {
                clear();
            } else if (action === 'clear-selection') {
                selection?.clear();
            } else if (action === 'create') {
                create();
            } else if (action === 'next-record' || action === 'previous-record') {
                move(action === 'next-record' ? 1 : -1);
            } else if (action === 'select') {
                const row = focusedRow();

                if (row) {
                    selection?.toggle(row);
                }
            } else if (action === 'bulk') {
                surface.querySelector<HTMLElement>('[data-entity-bulk] button:not(:disabled)')?.focus();
            } else if (action === 'extend-next' || action === 'extend-previous') {
                const { from, to } = focusRow(surface, action === 'extend-next' ? 1 : -1);

                if (to) {
                    selection?.extend(from ?? to, to);
                }
            } else {
                focusRow(surface, action === 'next' ? 1 : -1);
            }
        };

        document.addEventListener('keydown', key);

        return () => document.removeEventListener('keydown', key);
    }, [root]);
}
