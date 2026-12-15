import { router } from '@inertiajs/react';
import { useEffect } from 'react';

// A write made from the record panel leaves the rows behind it as they were. They are fetched again
// once the panel is closed on that same module. Going back mounts the page afresh, which is why the
// path lives outside any component.
let stalePath: string | null = null;

export function recordFormOptions(listProp: string) {
    return {
        preserveScroll: true,
        replace: true,
        only: ['detail', 'counts', 'nav', listProp],
        reset: [listProp],
    };
}

export function markListStale() {
    stalePath = window.location.pathname;
}

export function reloadList(listProp: string) {
    stalePath = null;
    router.reload({ only: [listProp, 'counts', 'nav'], reset: [listProp] });
}

export function useStaleList(listProp: string) {
    useEffect(
        () =>
            router.on('navigate', () => {
                const query = new URLSearchParams(window.location.search);

                if (stalePath === window.location.pathname) {
                    if (!query.has('panel') && !query.has('new')) {
                        reloadList(listProp);
                    }
                } else {
                    stalePath = null;
                }
            }),
        [listProp],
    );
}
