import { useEffect, useRef, useState } from 'react';

import type { Entity } from './types';

type Leaving<T> = { item: T; after: string | null };

export type Rendered<T> = { item: T; leaving: boolean; entering: boolean };

/** A row is either arriving or leaving, never both, so the two states share one class slot. */
export const rowMotionClass = (row: { leaving: boolean; entering: boolean }) =>
    row.leaving ? 'entity-row-leaving' : row.entering ? 'entity-row-entering' : undefined;

const EXIT_MS = 320;
const ENTER_MS = 280;
// A handful of rows changing is an event; the whole list changing is a different screen.
const BATCH = 3;

// Ported from Enan's useRowMotion (EP-B12): rows that just left the list stay rendered, inert, for
// one exit animation, so a trashed or restored record fades out instead of vanishing, and rows that
// just arrived rise in. Both are keyed off identity against the previous render, and both are
// skipped for a full replacement (a view, sort or search change), a first load, or a page of more
// rows.
export function useRowMotion<T extends Entity>(items: T[], pending: boolean): Rendered<T>[] {
    const previous = useRef<T[]>(items);
    const timers = useRef(new Set<ReturnType<typeof setTimeout>>());
    useEffect(() => {
        const active = timers.current;
        return () => {
            active.forEach((timer) => clearTimeout(timer));
            active.clear();
        };
    }, []);
    const [leaving, setLeaving] = useState<Leaving<T>[]>([]);
    const [entering, setEntering] = useState<string[]>([]);

    useEffect(() => {
        if (pending) {
            previous.current = [];

            return;
        }

        function schedule(callback: () => void, delay: number) {
            const timer = setTimeout(() => {
                timers.current.delete(timer);
                callback();
            }, delay);
            timers.current.add(timer);
        }

        const ids = new Set(items.map((item) => item.id));
        const before = previous.current;
        const beforeIds = new Set(before.map((item) => item.id));
        const gone = before
            .map((item, index): Leaving<T> => ({ item, after: before[index - 1]?.id ?? null }))
            .filter(({ item }) => !ids.has(item.id));
        const arrived = items.filter((item) => !beforeIds.has(item.id)).map((item) => item.id);
        const replaced = gone.length === before.length && items.length > 0;
        const fresh = before.length === 0;

        previous.current = items;

        if (arrived.length > 0 && !fresh && !replaced && arrived.length <= BATCH) {
            setEntering((current) => [...current, ...arrived]);
            schedule(() => setEntering((current) => current.filter((id) => !arrived.includes(id))), ENTER_MS);
        }

        if (gone.length === 0 || gone.length > BATCH || replaced) {
            return;
        }

        setLeaving((current) => [...current, ...gone]);
        schedule(() => setLeaving((current) => current.filter((entry) => !gone.includes(entry))), EXIT_MS);
    }, [items, pending]);

    const arriving = new Set(entering);

    if (leaving.length === 0) {
        return items.map((item) => ({ item, leaving: false, entering: arriving.has(item.id) }));
    }

    const rendered: Rendered<T>[] = [];
    const present = new Set(items.map((item) => item.id));
    const pushLeaving = (after: string | null) => {
        for (const entry of leaving) {
            if (entry.after === after && !present.has(entry.item.id)) {
                rendered.push({ item: entry.item, leaving: true, entering: false });
            }
        }
    };

    pushLeaving(null);

    for (const item of items) {
        rendered.push({ item, leaving: false, entering: arriving.has(item.id) });
        pushLeaving(item.id);
    }

    return rendered;
}
