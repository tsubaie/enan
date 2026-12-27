import { useEffect, useState } from 'react';
import { MIN_SEARCH_LENGTH, searchLength, type SearchHit } from '@/components/SearchPalette';

type ResponseState = {
    hits: SearchHit[];
    unavailable: string[];
};

const EMPTY: ResponseState = { hits: [], unavailable: [] };

const MIN_SEMANTIC_LENGTH = 3;
const LEXICAL_DEBOUNCE_MS = 200;
const SEMANTIC_DEBOUNCE_MS = 500;

function isValidHit(value: unknown): value is SearchHit {
    if (typeof value !== 'object' || value === null) {
        return false;
    }
    const candidate = value as Record<string, unknown>;
    return (
        typeof candidate.module === 'string' &&
        (candidate.kind === undefined || typeof candidate.kind === 'string') &&
        typeof candidate.id === 'string' &&
        typeof candidate.title === 'string' &&
        (candidate.subtitle === null || typeof candidate.subtitle === 'string') &&
        typeof candidate.href === 'string' &&
        candidate.href.startsWith('/') &&
        !candidate.href.startsWith('//') &&
        !candidate.href.includes('\\') &&
        (candidate.highlights === undefined ||
            (Array.isArray(candidate.highlights) && candidate.highlights.every((term) => typeof term === 'string'))) &&
        (candidate.excerpt === undefined || typeof candidate.excerpt === 'string') &&
        (candidate.related === undefined || typeof candidate.related === 'boolean') &&
        (candidate.rank === 0 || candidate.rank === 1)
    );
}

export function parseResponse(data: ResponseState): ResponseState {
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

export function useSearchResults(
    open: boolean,
    enabled: boolean,
    semanticEnabled: boolean,
    query: string,
    userKey: string | null,
) {
    const [pending, setPending] = useState(false);
    const [response, setResponse] = useState<ResponseState>(EMPTY);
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

        const identifier = /\p{Nd}/u.test(trimmed) && !/\s/u.test(trimmed);
        const shouldEnhance = semanticEnabled && length >= MIN_SEMANTIC_LENGTH && !identifier;
        const lexicalController = new AbortController();
        const semanticController = new AbortController();
        const timeout = setTimeout(() => {
            lexicalController.abort();
            semanticController.abort();
            setPending(false);
        }, 13000);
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
            if (!lexicalController.signal.aborted && [401, 403, 404].includes(res.status)) {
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

    return { response, pending };
}
