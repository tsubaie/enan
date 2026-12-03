import { router, usePage } from '@inertiajs/react';
import { useCallback, useState } from 'react';

import type { ListState } from '../core/types';
import { listUrl, showAllUrl } from '../core/url-state';

/** What the server resolved the list to (`Applied` in a module's index handler). */
export type AppliedFilters = { view: string; q: string | null; sort: string | null; default_view: string };

// The view, the search and the sort live in the address, and the server answers with the rows, the
// counts and what it resolved the address to. A change replaces the history entry, so Back leaves
// the list instead of replaying every keystroke of a search.
export function useListState(listProp: string, filters: AppliedFilters) {
    const { url } = usePage();
    const [pending, setPending] = useState(false);
    const state: ListState = { view: filters.view, q: filters.q ?? '', sort: filters.sort ?? '' };

    const visit = useCallback(
        (target: string, only: string[]) =>
            router.get(
                target,
                {},
                {
                    only,
                    reset: [listProp],
                    preserveState: true,
                    replace: true,
                    onStart: () => setPending(true),
                    onFinish: () => setPending(false),
                },
            ),
        [listProp],
    );

    // EP-B01: the open record is cleared with the change, so `detail` is asked for again.
    const change = useCallback(
        (patch: Partial<ListState>) => visit(listUrl(url, patch), [listProp, 'counts', 'filters', 'detail']),
        [visit, url, listProp],
    );

    return {
        state,
        /** The rows on screen belong to the list the reader has just left. */
        pending,
        change,
        clear: () => change({ view: 'all', q: '', sort: '' }),
        /** EP-B03: keeps the open record and widens the list around it. */
        showAll: () => visit(showAllUrl(url), [listProp, 'counts', 'filters']),
    };
}
