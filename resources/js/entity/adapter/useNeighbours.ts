import type { InfiniteScrollRef } from '@inertiajs/core';
import { useEffect, useRef, type RefObject } from 'react';

import type { Entity } from '../core/types';

// Ported from Enan's useEntityNeighbors (EP-B13): stepping from the open record to the one after
// or before it. At the end of the loaded rows it asks for more first, and steps once they arrive.
export function useNeighbours<T extends Entity>(
    items: T[],
    current: string | null,
    open: (id: string) => void,
    scroll: RefObject<InfiniteScrollRef | null>,
) {
    const waiting = useRef<string | null>(null);
    const index = items.findIndex((item) => item.id === current);
    const after = items[index + 1]?.id;

    useEffect(() => {
        if (waiting.current === null) {
            return;
        }

        // The reader went somewhere else while the rows were on their way.
        if (waiting.current !== current) {
            waiting.current = null;
        } else if (after) {
            waiting.current = null;
            open(after);
        }
    });

    return (step: 1 | -1) => {
        const next = index === -1 ? undefined : items[index + step];

        if (next) {
            open(next.id);
        } else if (step === 1 && index !== -1 && scroll.current?.hasNext()) {
            waiting.current = current;
            scroll.current.fetchNext();
        }
    };
}
