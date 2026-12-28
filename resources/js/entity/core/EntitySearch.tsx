import { Search, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Input } from '@/components/Input';

type Props = {
    /** The search the list is showing. */
    query: string;
    /** EP-B41: the module's own name for the field; the placeholder and the accessible name both. */
    label: string;
    search: (query: string) => void;
    /** Drops the search and the filters with it. */
    clear: () => void;
    /** Filters are narrowing the list, so there is something to clear without a word typed. */
    narrowed: boolean;
};

/** How long the reader must pause before a draft becomes the search. */
export const SEARCH_DELAY = 250;

// Ported from Enan's EntitySearch: typing is a draft that becomes the search after a pause. A
// search that changes from outside (Clear, Back) replaces a stale draft.
export function EntitySearch({ query, label, search, clear, narrowed }: Props) {
    const t = useTranslations('common');
    const field = useRef<HTMLInputElement>(null);
    const [draft, setDraft] = useState({ source: query, value: query });
    const [submitted, setSubmitted] = useState<string | null>(null);
    const value = draft.source === query || submitted === query ? draft.value : query;

    if (draft.source !== query) {
        setDraft({ source: query, value });
    }

    useEffect(() => {
        if (value === query) {
            return;
        }

        const timer = setTimeout(() => {
            setSubmitted(value);
            search(value);
        }, SEARCH_DELAY);

        return () => clearTimeout(timer);
    }, [value, query, search]);

    return (
        <div className="flex min-w-0 flex-1 items-center gap-2 rounded-button border border-input px-3 dark:bg-input/30 focus-within:border-ring focus-within:inset-ring-2 focus-within:inset-ring-ring/50">
            <Search aria-hidden={true} className="pointer-events-none size-4 shrink-0 text-text-muted" />
            <Input
                ref={field}
                type="search"
                className="flex-1 border-0 bg-transparent px-0 focus-visible:ring-0 dark:bg-transparent"
                aria-label={label}
                placeholder={label}
                value={value}
                onChange={(event) => setDraft({ source: query, value: event.target.value })}
            />
            {/* EP-B58: its place is kept, so it comes and goes without moving anything. */}
            <span className="-me-1 size-7 shrink-0">
                {(value !== '' || narrowed) && (
                    <button
                        type="button"
                        aria-label={t('clear')}
                        title={t('clear')}
                        className="relative grid size-7 cursor-pointer place-items-center rounded-full text-text-muted outline-none after:absolute after:-inset-2 hover:bg-text/10 hover:text-text focus-visible:ring-2 focus-visible:ring-ring"
                        onClick={() => {
                            setDraft({ source: query, value: '' });
                            clear();
                            field.current?.focus();
                        }}
                    >
                        <X aria-hidden={true} className="size-4" />
                    </button>
                )}
            </span>
        </div>
    );
}
