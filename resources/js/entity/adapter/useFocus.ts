import { usePage } from '@inertiajs/react';
import { useState } from 'react';

// EP-B44: a field shown in its expanded view is named in the address as `focus=<field>`, so a
// refresh or a shared link opens the same view. It is the record's state, not the server's: the
// address is read once, when the record opens, and written without a visit. A client-side visit
// would put the page's props back as they were when it began, over a save that answered meanwhile.
export function useFocus(field: string): [boolean, (focused: boolean) => void] {
    const { url } = usePage();
    const [focused, setFocused] = useState(
        () => new URL(url, 'http://entity.invalid').searchParams.get('focus') === field,
    );

    return [
        focused,
        (next) => {
            const target = new URL(window.location.href);

            if (next) {
                target.searchParams.set('focus', field);
            } else {
                target.searchParams.delete('focus');
            }

            const url = `${target.pathname}${target.search}`;
            const state: unknown = window.history.state;
            const page = (state as { page?: unknown } | null)?.page;

            // Inertia keeps the page, address included, in the history entry and puts it back on Back:
            // the entry is told as well, or a view the reader left would open again.
            window.history.replaceState(
                page && typeof page === 'object' ? { ...(state as object), page: { ...page, url } } : state,
                '',
                url,
            );
            setFocused(next);
        },
    ];
}
