import { router } from '@inertiajs/react';
import { createContext, use, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import {
    MIN_SEARCH_LENGTH,
    searchLength,
    SearchPalette,
    type SearchHit,
    type SearchScope,
} from '@/components/SearchPalette';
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

type ResponseState = {
    hits: SearchHit[];
    unavailable: string[];
};

const EMPTY: ResponseState = { hits: [], unavailable: [] };
const RECENT_LIMIT = 5;
const MIN_SEMANTIC_LENGTH = 3;
const LEXICAL_DEBOUNCE_MS = 200;
const SEMANTIC_DEBOUNCE_MS = 500;

function recentKey(userKey: string) {
    return `enan.search.recent.${userKey}`;
}

function isValidHit(value: unknown): value is SearchHit {
    if (typeof value !== 'object' || value === null) {
        return false;
    }
    const candidate = value as Record<string, unknown>;
    return (
        typeof candidate.module === 'string' &&
        typeof candidate.id === 'string' &&
        typeof candidate.title === 'string' &&
        (candidate.subtitle === null || typeof candidate.subtitle === 'string') &&
        typeof candidate.href === 'string' &&
        candidate.href.startsWith('/') &&
        !candidate.href.startsWith('//') &&
        !candidate.href.includes('\\') &&
        (candidate.excerpt === undefined || typeof candidate.excerpt === 'string') &&
        (candidate.related === undefined || typeof candidate.related === 'boolean') &&
        (candidate.rank === 0 || candidate.rank === 1)
    );
}

function parseResponse(data: ResponseState): ResponseState {
    if (
        !Array.isArray(data.hits) ||
        !data.hits.every(isValidHit) ||
        !Array.isArray(data.unavailable) ||
        !data.unavailable.every((module) => typeof module === 'string')
    ) {
        throw new Error();
    }
    return data;
}

function readRecent(userKey: string | null): SearchHit[] {
    if (!userKey || typeof window === 'undefined') {
        return [];
    }
    try {
        const raw = window.localStorage.getItem(recentKey(userKey));
        if (!raw) {
            return [];
        }
        const parsed: unknown = JSON.parse(raw);
        return Array.isArray(parsed) ? parsed.filter(isValidHit).slice(0, RECENT_LIMIT) : [];
    } catch {
        return [];
    }
}

function writeRecent(userKey: string | null, items: SearchHit[]) {
    if (!userKey || typeof window === 'undefined') {
        return;
    }
    try {
        if (items.length === 0) {
            window.localStorage.removeItem(recentKey(userKey));
        } else {
            window.localStorage.setItem(recentKey(userKey), JSON.stringify(items.slice(0, RECENT_LIMIT)));
        }
    } catch {
        // Storage can be unavailable in private browsing; recent hits are optional convenience.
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
    const [pending, setPending] = useState(false);
    const [response, setResponse] = useState<ResponseState>(EMPTY);
    const [recent, setRecent] = useState<SearchHit[]>(() => readRecent(userKey));
    // The palette has no trigger of its own, so focus goes back to whatever opened it.
    const opener = useRef<HTMLElement | null>(null);
    const show = useCallback(() => {
        opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
    }, []);

    useEffect(() => {
        setRecent(readRecent(userKey));
    }, [userKey]);

    const openPalette = useCallback(
        (initialQuery = '') => {
            setQuery(initialQuery);
            show();
        },
        [show],
    );

    const closePalette = useCallback(() => {
        setOpen(false);
        setQuery('');
        setResponse(EMPTY);
        setPending(false);
    }, []);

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

    // SEARCH-B09, SEARCH-B14: two-speed progressive search.
    // Pass 1 (200 ms): instant keyword search.
    // Pass 2 (500 ms, when semantic search is enabled and query >= 3 chars): hybrid semantic merge.
    // Both passes cancel cleanly via AbortController on any new keystroke or close.
    useEffect(() => {
        if (!open || !enabled) {
            setResponse(EMPTY);
            setPending(false);
            return;
        }

        const trimmed = query.trim();
        const length = searchLength(trimmed);
        if (length < MIN_SEARCH_LENGTH) {
            setResponse(EMPTY);
            setPending(false);
            return;
        }

        const identifier = /\d/u.test(trimmed) && !/\s/u.test(trimmed);
        const shouldEnhance = semanticEnabled && length >= MIN_SEMANTIC_LENGTH && !identifier;
        const lexicalController = new AbortController();
        const semanticController = new AbortController();
        const timeout = setTimeout(() => {
            lexicalController.abort();
            semanticController.abort();
            setPending(false);
        }, 10000);
        let lexicalDone = false;
        let semanticDone = !shouldEnhance;
        let semanticArrived = false;
        const updatePending = () => {
            if (lexicalDone && semanticDone) clearTimeout(timeout);
            setPending(!(lexicalDone && semanticDone));
        };

        setResponse(EMPTY);
        setPending(true);

        const checkResponse = (res: Response) => {
            if ([401, 403, 404].includes(res.status)) {
                lexicalController.abort();
                semanticController.abort();
                clearTimeout(timeout);
                setResponse(EMPTY);
                setPending(false);
            }
            return res.ok ? (res.json() as Promise<ResponseState>) : Promise.reject(new Error());
        };

        const lexicalTimer = setTimeout(() => {
            fetch(`/search?q=${encodeURIComponent(trimmed)}&mode=keyword`, {
                headers: { Accept: 'application/json' },
                signal: lexicalController.signal,
            })
                .then(checkResponse)
                .then(parseResponse)
                .then((data) => {
                    // Never overwrite a hybrid semantic response that already arrived.
                    if (lexicalController.signal.aborted) return;
                    if (!semanticArrived) {
                        setResponse(data);
                    }
                    lexicalDone = true;
                    updatePending();
                })
                .catch((error: unknown) => {
                    if (error instanceof DOMException && error.name === 'AbortError') {
                        return;
                    }
                    if (lexicalController.signal.aborted) return;
                    if (!semanticArrived) {
                        setResponse(EMPTY);
                    }
                    lexicalDone = true;
                    updatePending();
                });
        }, LEXICAL_DEBOUNCE_MS);

        const semanticTimer = shouldEnhance
            ? setTimeout(() => {
                  fetch(`/search?q=${encodeURIComponent(trimmed)}&mode=hybrid`, {
                      headers: { Accept: 'application/json' },
                      signal: semanticController.signal,
                  })
                      .then(checkResponse)
                      .then(parseResponse)
                      .then((data) => {
                          if (semanticController.signal.aborted) return;
                          semanticArrived = true;
                          setResponse(data);
                          semanticDone = true;
                          updatePending();
                      })
                      .catch((error: unknown) => {
                          if (error instanceof DOMException && error.name === 'AbortError') {
                              return;
                          }
                          if (semanticController.signal.aborted) return;
                          // SEARCH-B14: keep lexical results intact if semantic enhancement fails.
                          semanticDone = true;
                          updatePending();
                      });
              }, SEMANTIC_DEBOUNCE_MS)
            : null;

        return () => {
            clearTimeout(timeout);
            clearTimeout(lexicalTimer);
            if (semanticTimer !== null) {
                clearTimeout(semanticTimer);
            }
            lexicalController.abort();
            semanticController.abort();
        };
    }, [open, enabled, semanticEnabled, query, userKey]);

    const openHit = useCallback(
        (hit: SearchHit) => {
            setRecent((prev) => {
                const summary = { ...hit, excerpt: undefined, related: undefined };
                const next = [
                    summary,
                    ...prev.filter((item) => item.id !== hit.id || item.module !== hit.module),
                ].slice(0, RECENT_LIMIT);
                writeRecent(userKey, next);
                return next;
            });
            closePalette();
            router.visit(hit.href);
        },
        [closePalette, userKey],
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
                    onClearRecent={clearRecent}
                    onScope={handOver}
                />
            )}
        </SearchContext>
    );
}
