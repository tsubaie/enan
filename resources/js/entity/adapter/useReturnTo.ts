import { usePage } from '@inertiajs/react';

import { withReturn } from '../core/url-state';

/** EP-B57: links out of the open record that remember it, under `label`, as the way back. */
export function useReturnTo(label: string): (href: string) => string {
    const { url } = usePage();

    return (href) => withReturn(href, url, label);
}
