import { useRef, useState } from 'react';

/** `id` added to or taken from `selected`; without `on`, whichever it is not. */
export function toggled(selected: string[], id: string, on = !selected.includes(id)): string[] {
    const rest = selected.filter((other) => other !== id);

    return on ? [...rest, id] : rest;
}

/** Every id from `from` to `to` in the order the list shows them, both included. */
export function ranged(ids: string[], from: string, to: string): string[] {
    const [start, end] = [ids.indexOf(from), ids.indexOf(to)].sort((a, b) => a - b);

    return start === undefined || end === undefined || start < 0 ? [] : ids.slice(start, end + 1);
}

// The rows a bulk action will take. It lives with the page, not in the address: a selection is a
// step on the way to an action, not somewhere to come back to, and a link that carried one would
// name rows the next reader may not even have loaded. A row that leaves the list leaves the
// selection with it.
export function useSelection(ids: string[]) {
    const [mode, setMode] = useState(false);
    const [chosen, setChosen] = useState<string[]>([]);
    // Where a Shift extension began (EP-B06).
    const anchor = useRef<string | null>(null);
    const selected = chosen.filter((id) => ids.includes(id));

    const clear = () => {
        anchor.current = null;
        setChosen([]);
        setMode(false);
    };

    return {
        /** Rows show their checkboxes: the reader asked for them, or something is selected. */
        selecting: mode || selected.length > 0,
        selected,
        toggle: (id: string, on?: boolean) => {
            anchor.current = id;
            setChosen((current) => toggled(current, id, on));
        },
        /** EP-B06: selects every row between where the extension began and `to`. */
        extend: (from: string, to: string) => {
            anchor.current ??= from;

            const range = ranged(ids, anchor.current, to);

            setChosen((current) => [...new Set([...current, ...range])]);
        },
        start: () => setMode(true),
        clear,
    };
}
