import { router } from '@inertiajs/react';
import { useEffect } from 'react';

// A write made from the record panel leaves the rows behind it as they were. They are fetched again
// once the panel is closed. Going back mounts the page afresh, which is why the flag lives outside
// any component.
let stale = false;

export function markListStale() {
    stale = true;
}

export function reloadList(listProp: string) {
    stale = false;
    router.reload({ only: [listProp, 'counts', 'nav'], reset: [listProp] });
}

export function useStaleList(listProp: string) {
    useEffect(
        () =>
            router.on('navigate', () => {
                const query = new URLSearchParams(window.location.search);

                if (stale && !query.has('panel') && !query.has('new')) {
                    reloadList(listProp);
                }
            }),
        [listProp],
    );
}
