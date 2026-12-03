import { router, usePage } from '@inertiajs/react';

import { useEntityLayout, type Layout } from '../core/use-layout';

// EP-B29: the layout is in the address so a link opens the way it was sent, but it changes nothing
// the server answers with, so choosing one rewrites the address without a request.
export function useLayout(module: string) {
    const { url } = usePage();
    const fromUrl = new URL(url, window.location.origin).searchParams.get('layout');

    return useEntityLayout(module, fromUrl, (layout: Layout) => {
        const target = new URL(url, window.location.origin);

        if (layout) {
            target.searchParams.set('layout', layout);
        } else {
            target.searchParams.delete('layout');
        }

        router.replace({ url: `${target.pathname}${target.search}`, preserveState: true, preserveScroll: true });
    });
}
