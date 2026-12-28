import { useEffect, useState } from 'react';

/** Whether the box holds more than it shows below what is in view, so the fade says only what is true. */
export function useMoreBelow(box: { current: HTMLElement | null }) {
    const [more, setMore] = useState(false);

    useEffect(() => {
        const element = box.current;

        if (!element || typeof ResizeObserver === 'undefined') {
            return;
        }

        const measure = () => setMore(element.scrollHeight - element.scrollTop - element.clientHeight > 8);
        const watch = new ResizeObserver(measure);

        watch.observe(element);

        if (element.firstElementChild) {
            watch.observe(element.firstElementChild);
        }

        element.addEventListener('scroll', measure, { passive: true });
        measure();

        return () => {
            watch.disconnect();
            element.removeEventListener('scroll', measure);
        };
    }, [box]);

    return more;
}
