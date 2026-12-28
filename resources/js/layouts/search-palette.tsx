import { router } from '@inertiajs/react';
import { createContext, use, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import { SearchPalette, type SearchHit, type SearchScope } from '@/components/SearchPalette';
import { parseResponse, useSearchResults } from './useSearchResults';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';

type SearchApi = {
    open: (initialQuery?: string) => void;
    close: () => void;
    setScope: (scope: SearchScope | null) => void;
};

const SearchContext = createContext<SearchApi | null>(null);

export function useGlobalSearch() {
    return use(SearchContext);
}

// SEARCH-B12: an entity list registers itself while mounted so the palette offers to filter it in place.
export function useSearchScope(label: string, onSearch: (query: string) => void) {
    const api = useGlobalSearch();
    const latest = useRef(onSearch);
    latest.current = onSearch;

    useEffect(() => {
        if (!api) {
            return;
        }
        api.setScope({ label, search: (query) => latest.current(query) });

        return () => api.setScope(null);
    }, [api, label]);
}

const RECENT_LIMIT = 5;
type Recent = { kind: string; id: string };
function recentKey(userKey: string) {
    return `enan.search.recent.${userKey}`;
}

function identity(hit: SearchHit): Recent {
    return { kind: hit.kind ?? hit.module, id: hit.id };
}

function readRecent(userKey: string): Recent[] {
    try {
        const parsed: unknown = JSON.parse(localStorage.getItem(recentKey(userKey)) ?? '[]');
        if (!Array.isArray(parsed)) return [];
        return parsed
            .flatMap((item: unknown) => {
                if (
                    !item ||
                    typeof item !== 'object' ||
                    !('kind' in item) ||
                    !('id' in item) ||
                    typeof item.kind !== 'string' ||
                    typeof item.id !== 'string'
                )
                    return [];
                return [{ kind: item.kind, id: item.id }];
            })
            .slice(0, RECENT_LIMIT);
    } catch {
        return [];
    }
}

function writeRecent(userKey: string | null, items: Recent[]) {
    if (!userKey) return;
    try {
        if (items.length === 0) localStorage.removeItem(recentKey(userKey));
        else localStorage.setItem(recentKey(userKey), JSON.stringify(items.slice(0, RECENT_LIMIT)));
    } catch {
        // Private browsing may disable storage...
    }
}

export function SearchPaletteProvider({
    enabled,
    semanticEnabled = false,
    userKey = null,
    children,
}: {
    enabled: boolean;
    semanticEnabled?: boolean;
    userKey?: string | null;
    children: ReactNode;
}) {
    const desktop = useBreakpoint();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [scope, setScope] = useState<SearchScope | null>(null);
    const [recent, setRecent] = useState<SearchHit[]>([]);
    const showingHistory = enabled && open && query.trim() === '';
    // The palette has no trigger of its own, so focus goes back to whatever opened it.
    const opener = useRef<HTMLElement | null>(null);
    const show = useCallback(() => {
        opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
    }, []);

    useEffect(() => {
        if (userKey) writeRecent(userKey, readRecent(userKey));
    }, [userKey]);

    useEffect(() => {
        setRecent([]);
        if (!showingHistory || !userKey) return;
        const records = readRecent(userKey);
        if (!records.length) return;
        const controller = new AbortController();
        const params = new URLSearchParams({ records: JSON.stringify(records) });
        fetch(`/search/recent?${params}`, {
            signal: controller.signal,
            cache: 'no-store',
            headers: { Accept: 'application/json' },
        })
            .then((res) => (res.ok ? res.json() : Promise.reject(new Error())))
            .then(parseResponse)
            .then(({ hits }) => {
                if (controller.signal.aborted) return;
                setRecent(hits);
                writeRecent(userKey, hits.map(identity));
            })
            .catch(() => {
                if (!controller.signal.aborted) setRecent([]);
            });
        return () => controller.abort();
    }, [showingHistory, userKey]);

    const openPalette = useCallback(
        (initialQuery?: string) => {
            if (initialQuery !== undefined) setQuery(initialQuery);
            show();
        },
        [show],
    );

    const closePalette = useCallback(() => {
        setOpen(false);
        setQuery('');
        setRecent([]);
    }, []);

    useEffect(() => {
        closePalette();
    }, [userKey, closePalette]);

    const handleOpenChange = useCallback(
        (next: boolean) => {
            if (next) {
                show();
            } else {
                closePalette();
            }
        },
        [show, closePalette],
    );

    // SEARCH-B08: ⌘K / Ctrl+K opens or closes the palette without changing the URL.
    // Match `event.code === 'KeyK'` as well as `event.key` so it works on Arabic keyboard layouts,
    // and listen in the capture phase so it fires even when focus is inside an input or dialog.
    useEffect(() => {
        if (!enabled) {
            return;
        }

        function onKeyDown(event: KeyboardEvent) {
            if (
                (event.metaKey || event.ctrlKey) &&
                !event.altKey &&
                !event.shiftKey &&
                (event.code === 'KeyK' || event.key.toLowerCase() === 'k')
            ) {
                event.preventDefault();
                event.stopPropagation();
                if (open) {
                    closePalette();
                } else {
                    show();
                }
            }
        }

        window.addEventListener('keydown', onKeyDown, true);

        return () => window.removeEventListener('keydown', onKeyDown, true);
    }, [enabled, open, show, closePalette]);

    const { response, pending } = useSearchResults(open, enabled, semanticEnabled, query, userKey);
    const remember = useCallback(
        (hit: SearchHit) => {
            if (!userKey) return;
            const record = identity(hit);
            writeRecent(userKey, [
                record,
                ...readRecent(userKey).filter((item) => item.kind !== record.kind || item.id !== record.id),
            ]);
        },
        [userKey],
    );
    const openHit = useCallback(
        (hit: SearchHit) => {
            remember(hit);
            // Keep the phrase in this shell only. Reopening fetches fresh, authorized results.
            setOpen(false);
            router.visit(hit.href);
        },
        [remember],
    );
    // SEARCH-B28: the palette stays open so several results can be opened side by side.
    const openHitInNewTab = useCallback(
        (hit: SearchHit) => {
            remember(hit);
            window.open(hit.href, '_blank', 'noopener');
        },
        [remember],
    );
    const clearRecent = useCallback(() => {
        setRecent([]);
        writeRecent(userKey, []);
    }, [userKey]);

    const handOver = useCallback(() => {
        const phrase = query.trim();
        closePalette();
        scope?.search(phrase);
    }, [query, closePalette, scope]);

    const api = useMemo(() => ({ open: openPalette, close: closePalette, setScope }), [openPalette, closePalette]);

    return (
        <SearchContext value={api}>
            {children}
            {enabled && (
                <SearchPalette
                    compact={!desktop}
                    open={open}
                    returnFocus={opener}
                    query={query}
                    pending={pending}
                    hits={response.hits}
                    recent={recent}
                    unavailable={response.unavailable}
                    scope={scope}
                    onOpenChange={handleOpenChange}
                    onQueryChange={setQuery}
                    onOpenHit={openHit}
                    onOpenHitInNewTab={openHitInNewTab}
                    onClearRecent={clearRecent}
                    onScope={handOver}
                />
            )}
        </SearchContext>
    );
}
