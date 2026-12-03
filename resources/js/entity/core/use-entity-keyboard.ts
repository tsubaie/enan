import { useEffect, useRef, type RefObject } from 'react';

import { insidePopup } from './pointer-away';

type Options = {
    /** A record or the create form is open. */
    panel: boolean;
    /** The view or the search narrows the list, so Esc has something to clear. */
    narrowed: boolean;
    close: () => void;
    clear: () => void;
    create: () => void;
};

const FIELDS = 'input, textarea, select, [contenteditable=true], [role=combobox]';

/** What a key asks the surface for, or nothing when the key is not its to handle (EP-B06). */
export function keyAction(
    event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'defaultPrevented' | 'target'>,
    state: { panel: boolean; narrowed: boolean; inside: boolean },
): 'close' | 'clear' | 'leave-field' | 'create' | 'next' | 'previous' | null {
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
        return state.narrowed && state.inside ? 'clear' : null;
    }

    if (target?.closest(FIELDS)) {
        return null;
    }

    if (event.key === 'n') {
        return 'create';
    }

    if (state.panel) {
        return null;
    }

    if (event.key === 'ArrowDown' || event.key === 'j') {
        return 'next';
    }

    return event.key === 'ArrowUp' || event.key === 'k' ? 'previous' : null;
}

function focusRow(root: HTMLElement, step: number) {
    const rows = [...root.querySelectorAll<HTMLElement>('[data-row-id]')];
    const index = rows.findIndex((row) => row === document.activeElement);
    // From nowhere, either key lands on the first row.
    const next = index === -1 ? 0 : Math.max(0, Math.min(rows.length - 1, index + step));

    rows[next]?.focus();
}

// Ported from Enan's useEntityKeyboard. The listener is on the document, because opening a record
// takes focus off its row before the panel exists to receive it, and Esc has to work from there.
export function useEntityKeyboard(root: RefObject<HTMLElement | null>, options: Options) {
    const latest = useRef(options);

    useEffect(() => {
        latest.current = options;
    });

    useEffect(() => {
        const key = (event: KeyboardEvent) => {
            const surface = root.current;
            const { panel, narrowed, close, clear, create } = latest.current;

            if (!surface) {
                return;
            }

            // With focus nowhere (the body), the list is what the reader is looking at.
            const inside =
                event.target === document.body || (event.target instanceof Node && surface.contains(event.target));
            const action = keyAction(event, { panel, narrowed, inside });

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
            } else if (action === 'create') {
                create();
            } else {
                focusRow(surface, action === 'next' ? 1 : -1);
            }
        };

        document.addEventListener('keydown', key);

        return () => document.removeEventListener('keydown', key);
    }, [root]);
}
