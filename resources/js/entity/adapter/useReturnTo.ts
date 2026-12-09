import { usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';

import { returnOrigin, withReturn } from '../core/url-state';

// EP-B57: a record's name stays in this tab, never in the address, so a shared address does not
// carry it to someone who may not see that record.
const key = (href: string) => `enan:return:${href}`;

/** EP-B57: links out of the open record that remember it, under `label`, as the way back. */
export function useReturnTo(label: string): (href: string) => string {
    const { url } = usePage();
    const origin = returnOrigin(url);

    useEffect(() => {
        try {
            sessionStorage.setItem(key(origin), label);
        } catch {
            // Without storage the way back names its module instead.
        }
    }, [origin, label]);

    return (href) => withReturn(href, url);
}

const unchanging = () => () => {};

/** EP-B57: the name this tab remembers for the record at `href`, if it has seen it. */
export function useReturnLabel(href: string | null): string | null {
    return useSyncExternalStore(
        unchanging,
        () => {
            try {
                return href ? sessionStorage.getItem(key(href)) : null;
            } catch {
                return null;
            }
        },
        () => null,
    );
}
