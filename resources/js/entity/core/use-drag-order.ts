import { useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from 'react';

const GLIDE = 180;
const EASE = 'cubic-bezier(0.2, 0, 0, 1)';
const still = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
const sum = (boxes: DOMRect[]) => boxes.reduce((total, box) => total + box.height, 0);

type Drag = { id: string; from: number; to: number; dy: number; height: number; settling: boolean };

// Dragging a row by its grip to a new place among its siblings, the way sortable lists are built:
// nothing changes place in the page while the pointer is down. The dragged row follows the pointer
// on a transform, the rows it passes slide one row's height out of its way, and on release it
// settles into its slot before the order is handed over once. A change of order that did not come
// from a drag (a move control, a refusal) glides too. Dragging is never the only way: the caller
// keeps its own move controls for the keyboard and for a single press.
export function useDragOrder(ids: string[], commit: (ids: string[]) => Promise<void>) {
    const [order, setOrder] = useState<string[] | null>(null);
    const [drag, setDrag] = useState<Drag | null>(null);
    const rows = useRef(new Map<string, HTMLElement>());
    const tops = useRef(new Map<string, number>());
    // A dropped row is already where it belongs, so the order that follows it has nothing to glide.
    const placed = useRef(false);
    const shown = order ?? ids;
    const key = shown.join();

    useLayoutEffect(() => {
        const glide = !placed.current && !still();

        placed.current = false;

        for (const [id, element] of rows.current) {
            const top = element.getBoundingClientRect().top - (element.parentElement?.getBoundingClientRect().top ?? 0);
            const before = tops.current.get(id);

            if (glide && before !== undefined && before !== top && typeof element.animate === 'function') {
                element.animate([{ transform: `translateY(${before - top}px)` }, { transform: 'none' }], {
                    duration: GLIDE,
                    easing: EASE,
                });
            }

            tops.current.set(id, top);
        }
    }, [key]);

    const row = (id: string) => (element: HTMLElement | null) => {
        if (element) {
            rows.current.set(id, element);
        } else {
            rows.current.delete(id);
            tops.current.delete(id);
        }
    };

    const grip = (id: string) => ({
        onPointerDown: (event: ReactPointerEvent<HTMLElement>) => {
            const from = ids.indexOf(id);
            const boxes = ids.flatMap((other) => rows.current.get(other)?.getBoundingClientRect() ?? []);
            const own = boxes[from];
            const first = boxes[0];
            const last = boxes.at(-1);

            if (event.button !== 0 || drag || !own || !first || !last || boxes.length !== ids.length) {
                return;
            }

            const startY = event.clientY;
            const base = { id, from, height: own.height };
            let to = from;

            const move = (moved: PointerEvent) => {
                const dy = Math.min(Math.max(moved.clientY - startY, first.top - own.top), last.bottom - own.bottom);
                const middle = (box: DOMRect) => box.top + box.height / 2;

                // A row gives way once the dragged row's leading edge is past its middle.
                to =
                    from +
                    boxes.filter((box, at) => at > from && own.bottom + dy > middle(box)).length -
                    boxes.filter((box, at) => at < from && own.top + dy < middle(box)).length;
                setDrag({ ...base, to, dy, settling: false });
            };
            const end = (ended: PointerEvent) => {
                document.removeEventListener('pointermove', move);
                document.removeEventListener('pointerup', end);
                document.removeEventListener('pointercancel', end);

                const dropped = ended.type === 'pointerup' ? to : from;
                const rest =
                    dropped > from ? sum(boxes.slice(from + 1, dropped + 1)) : -sum(boxes.slice(dropped, from));

                setDrag({ ...base, to: dropped, dy: rest, settling: true });
                setTimeout(
                    () => {
                        const next = ids.filter((other) => other !== id);

                        next.splice(dropped, 0, id);
                        placed.current = dropped !== from;
                        setDrag(null);

                        if (dropped !== from) {
                            // The dropped order stays on screen until the write and the rows behind it land.
                            setOrder(next);
                            void commit(next).finally(() => setOrder(null));
                        }
                    },
                    still() ? 0 : GLIDE,
                );
            };

            event.preventDefault();
            document.addEventListener('pointermove', move);
            document.addEventListener('pointerup', end);
            document.addEventListener('pointercancel', end);
            setDrag({ ...base, to, dy: 0, settling: false });
        },
    });

    const style = (id: string): CSSProperties | undefined => {
        if (!drag) {
            return undefined;
        }

        const glide = still() ? 'none' : `transform ${GLIDE}ms ${EASE}`;

        if (id === drag.id) {
            return { transform: `translateY(${drag.dy}px)`, transition: drag.settling ? glide : 'none' };
        }

        const at = ids.indexOf(id);
        const shift =
            drag.from < at && at <= drag.to ? -drag.height : drag.to <= at && at < drag.from ? drag.height : 0;

        return { transform: `translateY(${shift}px)`, transition: glide };
    };

    return { order: shown, dragging: drag?.id ?? null, row, grip, style };
}
