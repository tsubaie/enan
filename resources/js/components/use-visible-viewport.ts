import { useEffect } from 'react';

// Keeps `--visible-top` and `--visible-height` on the page's root while `active`: the part of the
// page on show above a phone's keyboard. iOS lays its keyboard over the page and slides the page
// under it, so `100dvh` and a fixed `top: 0` both miss the part that can be seen.
export function useVisibleViewport(active: boolean) {
    useEffect(() => {
        const view = window.visualViewport;

        if (!active || !view) {
            return;
        }

        const { style } = document.documentElement;
        const clear = () => {
            style.removeProperty('--visible-top');
            style.removeProperty('--visible-height');
        };
        const measure = () => {
            // Pinched in, the reader is looking at a part of the window, which keeps its size.
            if (view.scale > 1.01) {
                clear();

                return;
            }

            style.setProperty('--visible-top', `${view.offsetTop}px`);
            style.setProperty('--visible-height', `${view.height}px`);
        };

        measure();
        view.addEventListener('resize', measure);
        view.addEventListener('scroll', measure);

        return () => {
            view.removeEventListener('resize', measure);
            view.removeEventListener('scroll', measure);
            clear();
        };
    }, [active]);
}
