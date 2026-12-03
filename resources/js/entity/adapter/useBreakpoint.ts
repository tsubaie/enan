import { useSyncExternalStore } from 'react';

// ADR 0087: the app has one breakpoint, and this is the only place that asks the window about it.
const query = '(min-width: 1024px)';

function subscribe(notify: () => void) {
    const media = window.matchMedia(query);

    media.addEventListener('change', notify);

    return () => media.removeEventListener('change', notify);
}

/** Whether the window is at least 1024 px wide. The server renders the desktop layout. */
export function useBreakpoint(): boolean {
    return useSyncExternalStore(
        subscribe,
        () => window.matchMedia(query).matches,
        () => true,
    );
}
