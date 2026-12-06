import { useLayoutEffect, useRef, type RefObject } from 'react';

export const GLIDE = 180;
export const EASE = 'cubic-bezier(0.2, 0, 0, 1)';
export const still = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

type Place = { x: number; y: number };

const placeOf = (element: HTMLElement): Place => {
    const box = element.getBoundingClientRect();
    const parent = element.parentElement?.getBoundingClientRect();

    return { x: box.left - (parent?.left ?? 0), y: box.top - (parent?.top ?? 0) };
};

// When the same elements change places, each one slides from where it was to where it is now
// (first, last, invert, play), on both axes, so a swap in a grid can be followed by eye. A change
// of which elements are shown (a filter, a search, a page) is not a move and does not slide, and
// neither is an order the caller has already put in place (`placed`, which is read and cleared).
// With reduced motion the elements simply change places.
export function useSlide(ids: string[], placed?: RefObject<boolean>, duration = GLIDE) {
    const elements = useRef(new Map<string, HTMLElement>());
    const places = useRef(new Map<string, Place>());
    const last = useRef({ key: '', set: '' });
    const key = ids.join();
    const set = [...ids].sort().join();

    // Every commit records where each element sits, so the next move starts from the latest layout.
    // shortcut: a resize that renders nothing leaves the last places stale for one slide; listen for resizes if that shows.
    useLayoutEffect(() => {
        const reordered = last.current.key !== key;
        const moved = reordered && last.current.set === set && !placed?.current && !still();

        last.current = { key, set };

        if (reordered && placed) {
            placed.current = false;
        }

        places.current = new Map(
            [...elements.current].map(([id, element]) => {
                const now = placeOf(element);
                const before = places.current.get(id);

                if (
                    moved &&
                    before &&
                    (before.x !== now.x || before.y !== now.y) &&
                    typeof element.animate === 'function'
                ) {
                    element.animate(
                        [
                            { transform: `translate(${before.x - now.x}px, ${before.y - now.y}px)` },
                            { transform: 'none' },
                        ],
                        { duration, easing: EASE },
                    );
                }

                return [id, now] as const;
            }),
        );
    });

    // A new callback each render is detached and attached again, so a detach forgets only the element.
    const ref = (id: string) => (element: HTMLElement | null) => {
        if (element) {
            elements.current.set(id, element);
        } else {
            elements.current.delete(id);
        }
    };

    return { ref, elements };
}
