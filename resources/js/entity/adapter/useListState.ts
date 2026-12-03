import { router, usePage } from '@inertiajs/react';
import { useCallback, useState } from 'react';

import type { ListPatch, ListState } from '../core/types';
import { listUrl, showAllUrl } from '../core/url-state';

/** What the server resolved the list to (`Applied` in a module's index handler). */
export type AppliedFilters = { view: string; q: string | null; sort: string | null; default_view: string } & Record<
    string,
    string | null
>;

// The view, the search and the sort live in the address, and the server answers with the rows, the
// counts and what it resolved the address to. A change replaces the history entry, so Back leaves
// the list instead of replaying every keystroke of a search.
export function useListState(listProp: string, filters: AppliedFilters, facets: string[] = []) {
    const { url } = usePage();
    const [pending, setPending] = useState(false);
    // EP-B16: the last list the reader asked for did not arrive.
    const [failed, setFailed] = useState<(() => void) | null>(null);
    const state: ListState = {
        view: filters.view,
        q: filters.q ?? '',
        sort: filters.sort ?? '',
        facets: Object.fromEntries(facets.map((key) => [key, filters[key] ?? ''])),
    };

    const visit = useCallback(
        (target: string, only: string[]) => {
            const fail = () => {
                setFailed(() => () => visit(target, only));

                // Said in the list's place, so Inertia does not put its own error dialog over the page.
                return false;
            };

            router.get(
                target,
                {},
                {
                    only,
                    reset: [listProp],
                    preserveState: true,
                    replace: true,
                    onStart: () => {
                        setPending(true);
                        setFailed(null);
                    },
                    onFinish: () => setPending(false),
                    onHttpException: fail,
                    onNetworkError: fail,
                },
            );
        },
        [listProp],
    );

    // EP-B01: the open record is cleared with the change, so `detail` is asked for again.
    const change = useCallback(
        (patch: ListPatch) => visit(listUrl(url, patch), [listProp, 'counts', 'filters', 'detail']),
        [visit, url, listProp],
    );

    return {
        state,
        /** The rows on screen belong to the list the reader has just left. */
        pending,
        /** Asks again for the list that failed to load, or null when the last one arrived. */
        retry: failed,
        change,
        clear: () =>
            change({ view: 'all', q: '', sort: '', facets: Object.fromEntries(facets.map((key) => [key, ''])) }),
        /** EP-B03: keeps the open record and widens the list around it. */
        showAll: () => visit(showAllUrl(url, facets), [listProp, 'counts', 'filters']),
    };
}
