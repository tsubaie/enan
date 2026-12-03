import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import type { PanelState } from '../core/types';
import { panelKey, panelUrl, readPanel } from '../core/url-state';

const closed: PanelState = { panel: null, creating: false };

// ADR 0086: the open record lives in the address as `?panel=<id>` and arrives as the `detail` prop
// of the same page. Every change is an Inertia visit, never a raw history write, so Back and
// Forward restore the right props.
export function usePanelState(detailProp: string) {
    const { url } = usePage();
    const current = readPanel(url);
    // What a visit in flight is heading for, so a click answers before the server does.
    const [target, setTarget] = useState<PanelState | null>(null);
    // EP-B02: whether the open panel added a history entry in this page session.
    const pushed = useRef(false);
    // EP-B16: the record the reader asked for did not arrive. The address has not moved, so the
    // panel stays on what was asked for and says so.
    const [failed, setFailed] = useState<PanelState | null>(null);

    const state = target ?? failed ?? current;
    const open = panelKey(current) !== null;

    useEffect(() => {
        if (!open) {
            pushed.current = false;
        }
    }, [open]);

    function visit(next: PanelState, replace: boolean) {
        const fail = () => {
            setFailed(next);

            // Said in the record's place, so Inertia does not put its own error dialog over the page.
            return false;
        };

        router.get(
            panelUrl(url, next),
            {},
            {
                only: [detailProp],
                preserveState: true,
                preserveScroll: true,
                replace,
                onStart: () => {
                    setTarget(next);
                    setFailed(null);
                },
                onFinish: () => setTarget(null),
                onHttpException: fail,
                onNetworkError: fail,
            },
        );
    }

    // EP-B02: opening from closed adds a history entry; switching replaces it.
    function show(next: PanelState) {
        if (!open) {
            pushed.current = true;
        }

        visit(next, open);
    }

    return {
        state,
        /** A visit is on its way, so the record on screen may not be the one asked for yet. */
        loading: target !== null,
        /** Asks again for the record that failed to load, or null when the last one arrived. */
        retry: failed && target === null ? () => show(failed) : null,
        open: (id: string) => show({ panel: id, creating: false }),
        create: () => show({ panel: null, creating: true }),
        // EP-B02: closing goes back one entry when this session opened the panel, else replaces it.
        close: () => {
            // Nothing was opened, so there is nothing in the address to close.
            if (failed) {
                setFailed(null);

                if (!open) {
                    pushed.current = false;
                }

                return;
            }

            if (!pushed.current) {
                visit(closed, true);

                return;
            }

            // Going back takes a moment to reach the page; a second Esc in that moment must not go
            // back twice and leave the list.
            pushed.current = false;
            window.history.back();
        },
    };
}
