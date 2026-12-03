import { useSyncExternalStore } from 'react';

// Ported from Enan's useEntityLayout (EP-B29): which presentation the list is read in. Two stores,
// deliberately. The address is the truth while it says anything, so a link opens in the layout it
// was sent in. Local storage remembers the last explicit choice per module, so coming back
// tomorrow does not undo it. The address is not written until the reader chooses, which keeps a
// remembered preference out of every link they share.
const key = (module: string) => `enan.layout.${module}`;
const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
    listeners.add(listener);
    window.addEventListener('storage', listener);

    return () => {
        listeners.delete(listener);
        window.removeEventListener('storage', listener);
    };
}

function read(module: string) {
    try {
        return window.localStorage.getItem(key(module));
    } catch {
        // A browser that refuses storage still switches; it just does not remember.
        return null;
    }
}

export type Layout = '' | 'table';

/** `fromUrl` is the address's `layout`; `write` puts a new one there. */
export function useEntityLayout(module: string, fromUrl: string | null, write: (layout: Layout) => void) {
    const remembered = useSyncExternalStore(
        subscribe,
        () => read(module),
        () => null,
    );
    const value = fromUrl || remembered;

    return {
        layout: (value === 'table' ? 'table' : '') as Layout,
        setLayout: (layout: Layout) => {
            try {
                window.localStorage.setItem(key(module), layout);
            } catch {
                // As above: the choice still applies to this page through the address.
            }

            for (const listener of listeners) {
                listener();
            }

            write(layout);
        },
    };
}
