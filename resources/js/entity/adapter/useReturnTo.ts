import { usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import { useTranslations } from 'use-intl';

import { returnOrigin, withReturn, type RecordPage } from '../core/url-state';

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

/** EP-B57: forgets every remembered name, so the next person in this tab sees none of them. */
export function forgetReturnNames() {
    try {
        for (const name of Object.keys(sessionStorage)) {
            if (name.startsWith(key(''))) {
                sessionStorage.removeItem(name);
            }
        }
    } catch {
        // Nothing was stored.
    }
}

const unchanging = () => () => {};

/** EP-B57: what the way back is called: the record's name when this tab has seen it, else its module's. */
export function useReturnLabel(back: { href: string; page: RecordPage } | null): string | null {
    const common = useTranslations('common');
    const remembered = useSyncExternalStore(
        unchanging,
        () => {
            try {
                return back && sessionStorage.getItem(key(back.href));
            } catch {
                return null;
            }
        },
        () => null,
    );

    return back && (remembered ?? common(back.page));
}
