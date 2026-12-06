import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';

/**
 * The capsule under the chosen one of a few side-by-side choices, slid from the last choice to the
 * next. `chosen` selects the chosen element inside the group. The group is `relative isolate` and
 * holds a `<span ref={pill} className="glide …" />`. Until `gliding` is true (the server's markup)
 * the chosen element paints its own capsule, so the choice is never unmarked.
 */
export function useGlide<G extends HTMLElement>(chosen: string) {
    const group = useRef<G>(null);
    const pill = useRef<HTMLSpanElement>(null);
    const [gliding, setGliding] = useState(false);

    const place = useCallback(() => {
        const target = group.current?.querySelector<HTMLElement>(chosen);

        if (!pill.current || !target) {
            return;
        }

        // Physical on purpose: offsetLeft is measured from the left edge in both directions.
        pill.current.style.width = `${target.offsetWidth}px`;
        pill.current.style.transform = `translateX(${target.offsetLeft}px)`;
    }, [chosen]);

    // After every render: the choice, a label's wording or the language may have changed.
    useLayoutEffect(place);

    useLayoutEffect(() => {
        setGliding(true);

        // The first placement is not a move: the capsule slides only from the next frame on.
        const frame = requestAnimationFrame(() => pill.current?.setAttribute('data-ready', ''));

        return () => cancelAnimationFrame(frame);
    }, []);

    useEffect(() => {
        if (!group.current || typeof ResizeObserver === 'undefined') {
            return;
        }

        // A web font arriving changes the widths without a render.
        const watch = new ResizeObserver(place);

        watch.observe(group.current);

        return () => watch.disconnect();
    }, [place]);

    return { group, pill, gliding };
}
