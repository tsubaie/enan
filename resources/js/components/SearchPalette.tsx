import {
    Clock,
    CornerDownLeft,
    Landmark,
    ListTodo,
    Loader2,
    NotebookPen,
    Search,
    SearchX,
    Target,
    UsersRound,
    X,
    type LucideIcon,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { Input } from '@/components/Input';
import { cn } from '@/lib/cn';
import { useCount, usePlainDate } from '@/lib/format';

export const MIN_SEARCH_LENGTH = 2;

export function searchLength(value: string) {
    return Array.from(value.normalize('NFKC').trim()).filter((letter) => {
        const code = letter.charCodeAt(0);
        // U+0660–0669 are the Arabic-Indic digits, which count.
        return code !== 0x640 && (code < 0x64b || code > 0x670 || (code >= 0x660 && code <= 0x669));
    }).length;
}

export type SearchHit = {
    kind?: string;
    module: string;
    id: string;
    title: string;
    subtitle: string | null;
    href: string;
    rank: 0 | 1;
    excerpt?: string;
    related?: boolean;
};

export type SearchScope = {
    label: string;
    search: (query: string) => void;
};

const searchableModules = ['tasks', 'notes', 'people', 'committees', 'kpis'] as const;

const moduleIcons: Record<string, LucideIcon> = {
    tasks: ListTodo,
    notes: NotebookPen,
    people: UsersRound,
    committees: Landmark,
    kpis: Target,
};

type PaletteProps = {
    compact?: boolean;
    open: boolean;
    /** Where focus goes when the palette closes; it has no trigger of its own. */
    returnFocus?: RefObject<HTMLElement | null>;
    query: string;
    pending: boolean;
    reranked?: boolean;
    hits: SearchHit[];
    recent?: SearchHit[];
    unavailable: string[];
    scope: SearchScope | null;
    onOpenChange: (open: boolean) => void;
    onQueryChange: (query: string) => void;
    onOpenHit: (hit: SearchHit) => void;
    onClearRecent?: () => void;
    onScope: () => void;
};

// SEARCH-B08, B10, B12: Spotlight-style palette in the upper third of the screen on desktop and a
// bottom sheet on mobile. Pure component (ADR 0085): navigation and fetching live in layouts/search-palette.
export function SearchPalette({
    compact = false,
    open,
    returnFocus,
    query,
    pending,
    reranked = false,
    hits,
    recent = [],
    unavailable,
    scope,
    onOpenChange,
    onQueryChange,
    onOpenHit,
    onClearRecent,
    onScope,
}: PaletteProps) {
    const t = useTranslations('common');
    const count = useCount();
    const inputRef = useRef<HTMLInputElement>(null);
    const listRef = useRef<HTMLDivElement>(null);

    const trimmed = query.trim();
    const emptyQuery = trimmed.length === 0;
    const short = searchLength(trimmed) < MIN_SEARCH_LENGTH;
    const showingRecent = emptyQuery && recent.length > 0;
    const hasScopeRow = scope !== null && !short;

    // Keep the ranked order, including when the same module appears in separate runs.
    const [expandedQuery, setExpandedQuery] = useState<string | null>(null);
    const expanded = expandedQuery === trimmed;
    const relatedCount = hits.filter((hit) => hit.related).length;
    const groups = useMemo(() => {
        const sections: [string, SearchHit[]][] = [];
        const related: SearchHit[] = [];

        for (const hit of hits) {
            if (hit.related) {
                if (expanded || related.length < 3) related.push(hit);
                continue;
            }
            const previous = sections.at(-1);
            if (previous?.[0] === hit.module) {
                previous[1].push(hit);
            } else {
                sections.push([hit.module, [hit]]);
            }
        }

        if (related.length > 0) sections.push(['related', related]);
        return sections;
    }, [hits, expanded]);

    // Ordered flat list of displayed hits matching visual order for ↑/↓/Enter navigation (SEARCH-B08).
    const orderedHits = useMemo(
        () => (showingRecent ? recent : groups.flatMap(([, items]) => items)),
        [showingRecent, recent, groups],
    );
    const rowKeys = useMemo(() => {
        const keys = orderedHits.map((hit) => `${hit.kind ?? hit.module}:${hit.id}`);
        return hasScopeRow ? ['scope', ...keys] : keys;
    }, [hasScopeRow, orderedHits]);
    const totalRows = rowKeys.length;

    // SEARCH-B14: track selection by stable row key so late-arriving semantic hits never shift
    // the keyboard-highlighted row out from under Enter.
    const [selection, setSelection] = useState<{ query: string; key: string | null }>({ query: trimmed, key: null });
    const lastActiveRef = useRef<{ query: string; key: string | null }>({ query: trimmed, key: null });

    const preferredKey = !open
        ? null
        : selection.query === trimmed && selection.key !== null
          ? selection.key
          : lastActiveRef.current.query === trimmed
            ? lastActiveRef.current.key
            : null;
    const matchedIndex = preferredKey !== null ? rowKeys.indexOf(preferredKey) : -1;
    const clampedActive = totalRows === 0 ? -1 : preferredKey !== null ? matchedIndex : 0;

    useEffect(() => {
        if (!open) {
            setExpandedQuery(null);
            setSelection({ query: '', key: null });
            lastActiveRef.current = { query: '', key: null };
            return;
        }
        lastActiveRef.current = {
            query: trimmed,
            key: clampedActive >= 0 ? (rowKeys[clampedActive] ?? null) : preferredKey,
        };
    }, [open, trimmed, clampedActive, rowKeys, preferredKey]);

    // Keep the keyboard-selected row scrolled into view inside the results container.
    useEffect(() => {
        if (clampedActive < 0 || !listRef.current) {
            return;
        }
        const row = listRef.current.querySelector<HTMLElement>(`[data-row-index="${clampedActive}"]`);
        row?.scrollIntoView?.({ block: 'nearest' });
    }, [clampedActive]);

    function selectIndex(index: number) {
        setSelection({ query: trimmed, key: rowKeys[index] ?? null });
    }

    function handleOpenChange(next: boolean) {
        if (!next) {
            setSelection({ query: '', key: null });
            lastActiveRef.current = { query: '', key: null };
        }
        onOpenChange(next);
    }

    function handleQuery(next: string) {
        setExpandedQuery(null);
        const nextTrimmed = next.trim();
        setSelection({ query: nextTrimmed, key: null });
        lastActiveRef.current = { query: nextTrimmed, key: null };
        onQueryChange(next);
    }

    function clearQuery() {
        handleQuery('');
        inputRef.current?.focus();
    }

    function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
        if (totalRows === 0) {
            return;
        }
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            selectIndex((clampedActive + 1) % totalRows);
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            selectIndex(clampedActive < 0 ? totalRows - 1 : (clampedActive - 1 + totalRows) % totalRows);
        } else if (event.key === 'Enter' && clampedActive >= 0) {
            event.preventDefault();
            if (hasScopeRow && clampedActive === 0) {
                onScope();
            } else {
                const hit = orderedHits[hasScopeRow ? clampedActive - 1 : clampedActive];
                if (hit) {
                    onOpenHit(hit);
                }
            }
        }
    }

    let rowIndex = hasScopeRow ? 1 : 0;

    return (
        <Dialog open={open} onOpenChange={handleOpenChange}>
            <DialogContent
                sheet={true}
                closeLabel={null}
                finalFocus={returnFocus ?? true}
                className="search-palette gap-0 overflow-hidden rounded-t-[24px] p-0 lg:top-[16dvh] lg:max-w-[660px] lg:translate-y-0 lg:rounded-[24px]"
            >
                <DialogTitle className="sr-only">{t('search')}</DialogTitle>
                <DialogDescription className="sr-only">{t('globalSearch.description')}</DialogDescription>

                {/* Spotlight input bar */}
                <div className="flex items-center gap-3 px-5 py-1">
                    {pending ? (
                        <Loader2
                            aria-hidden={true}
                            className="size-5 shrink-0 animate-spin text-text-muted motion-reduce:animate-none"
                            strokeWidth={2}
                        />
                    ) : (
                        <Search
                            aria-hidden={true}
                            className="size-5 shrink-0 text-text-muted transition-colors"
                            strokeWidth={1.9}
                        />
                    )}
                    <Input
                        ref={inputRef}
                        autoFocus={true}
                        type="search"
                        autoComplete="off"
                        spellCheck={false}
                        aria-label={t('search')}
                        placeholder={compact ? t('globalSearch.everywhere') : t('globalSearch.placeholder')}
                        className="h-12 border-0 bg-transparent px-0 text-base font-normal shadow-none placeholder:text-text-muted focus-visible:ring-0 dark:bg-transparent lg:h-14 lg:text-lg"
                        value={query}
                        onChange={(event) => handleQuery(event.target.value)}
                        onKeyDown={handleKeyDown}
                    />
                    {query.length > 0 && (
                        <button
                            type="button"
                            aria-label={t('clear')}
                            className="press inline-flex size-8 shrink-0 items-center justify-center rounded-full text-text-muted transition-colors hover:bg-muted hover:text-text focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none"
                            onClick={clearQuery}
                        >
                            <X aria-hidden={true} className="size-4" />
                        </button>
                    )}
                    <button
                        type="button"
                        aria-label={t('close')}
                        onClick={() => handleOpenChange(false)}
                        className={cn(
                            'inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-text-muted hover:bg-surface-raised hover:text-text',
                            query.length > 0 && 'hidden lg:inline-flex',
                        )}
                    >
                        <kbd
                            translate="no"
                            className="hidden rounded-md border border-border/70 px-1.5 py-1 font-sans text-xs leading-none lg:inline-flex"
                        >
                            Esc
                        </kbd>
                        <X aria-hidden className="size-4 lg:hidden" />
                    </button>
                </div>

                <div aria-hidden={true} className="mx-5 h-px bg-border" />

                {/* Results body */}
                <div
                    ref={listRef}
                    className="max-h-[54dvh] min-h-28 overflow-y-auto px-2.5 py-2"
                    role="listbox"
                    aria-label={t('search')}
                >
                    {hasScopeRow && (
                        <Button
                            variant="ghost"
                            role="option"
                            data-row-index={0}
                            aria-selected={clampedActive === 0}
                            data-active={clampedActive === 0 ? '' : undefined}
                            className={cn(
                                'spotlight-hit mb-1.5 h-auto w-full justify-start gap-3 rounded-xl border-0 px-2.5 py-2 text-start font-normal transition-colors focus-visible:ring-0',
                                clampedActive === 0 && 'bg-muted/80 text-text',
                            )}
                            onMouseEnter={() => selectIndex(0)}
                            onClick={onScope}
                        >
                            <span
                                className={cn(
                                    'inline-flex size-8 shrink-0 items-center justify-center rounded-xl transition-colors',
                                    clampedActive === 0
                                        ? 'bg-accent-soft text-accent'
                                        : 'bg-surface-raised/70 text-text-muted',
                                )}
                            >
                                <Search aria-hidden={true} className="size-4" />
                            </span>
                            <span className="min-w-0 flex-1 truncate text-sm" dir="auto">
                                {t('globalSearch.scope', { module: scope.label, query: trimmed })}
                            </span>
                            {clampedActive === 0 && (
                                <CornerDownLeft
                                    aria-hidden={true}
                                    className="size-3.5 shrink-0 text-text-muted rtl:-scale-x-100"
                                />
                            )}
                        </Button>
                    )}

                    {reranked && !showingRecent && (
                        <p role="status" className="mx-2 mb-2 text-xs text-text-muted">
                            {t('globalSearch.reranked')}
                        </p>
                    )}
                    {unavailable.length > 0 && (
                        <p
                            role="status"
                            className="mx-1 mb-1.5 rounded-xl bg-warning/10 px-3 py-2 text-xs text-warning"
                        >
                            {t('globalSearch.unavailable', {
                                modules: unavailable.map((name) => moduleLabel(t, name)).join(', '),
                            })}
                        </p>
                    )}

                    {showingRecent ? (
                        <section className="mb-1">
                            <div className="mx-2 mt-1 mb-1.5 flex items-center justify-between gap-2">
                                <h2 className="flex items-center gap-1.5 text-xs font-medium ltr:tracking-wider text-text-muted uppercase">
                                    <Clock aria-hidden={true} className="size-3.5" />
                                    {t('globalSearch.recent')}
                                </h2>
                                {onClearRecent && (
                                    <button
                                        type="button"
                                        className="press min-h-8 rounded-md px-1.5 py-0.5 text-xs text-text-muted transition-colors hover:bg-muted hover:text-text"
                                        onClick={onClearRecent}
                                    >
                                        {t('globalSearch.clearRecent')}
                                    </button>
                                )}
                            </div>
                            {recent.map((hit) => {
                                const index = rowIndex;
                                rowIndex += 1;

                                return (
                                    <HitRow
                                        key={`recent:${hit.kind ?? hit.module}:${hit.id}`}
                                        hit={hit}
                                        query=""
                                        index={index}
                                        selected={clampedActive === index}
                                        onSelect={() => selectIndex(index)}
                                        onOpen={() => onOpenHit(hit)}
                                    />
                                );
                            })}
                        </section>
                    ) : short ? (
                        <div className="grid justify-items-center gap-2.5 px-3 py-5 text-center">
                            <p className="text-[0.8125rem] text-text-muted rtl:text-sm dark:text-text-muted/75">
                                {t('globalSearch.hint')}
                            </p>
                            {emptyQuery && (
                                <div className="flex flex-wrap items-center justify-center gap-1.5">
                                    {searchableModules.map((module) => {
                                        const Icon = moduleIcons[module];
                                        return (
                                            <span
                                                key={module}
                                                className="inline-flex items-center gap-1.5 rounded-lg border border-border/25 px-2 py-1 text-xs text-text-muted/85 rtl:text-[0.8125rem] dark:text-text-muted/60"
                                            >
                                                {Icon && (
                                                    <Icon aria-hidden={true} className="size-3 text-text-faint/70" />
                                                )}
                                                {moduleLabel(t, module)}
                                            </span>
                                        );
                                    })}
                                </div>
                            )}
                        </div>
                    ) : orderedHits.length === 0 ? (
                        <div className="grid justify-items-center gap-2 px-4 py-8 text-center">
                            {!pending && (
                                <span className="inline-flex size-10 items-center justify-center rounded-full bg-surface-raised/80 text-text-muted">
                                    <SearchX aria-hidden={true} className="size-5" strokeWidth={1.75} />
                                </span>
                            )}
                            <p className="text-sm text-text-muted">
                                {pending ? t('loading') : t('globalSearch.empty', { query: trimmed })}
                            </p>
                        </div>
                    ) : (
                        groups.map(([module, items]) => (
                            <section key={items[0]?.id} className="mb-2 last:mb-0">
                                <div className="mx-2 mt-2 mb-1 flex items-center justify-between gap-2 first:mt-0.5">
                                    <h2 className="text-xs font-medium ltr:tracking-wider text-text-muted uppercase">
                                        {module === 'related' ? t('globalSearch.related') : moduleLabel(t, module)}
                                    </h2>
                                    <span className="text-xs font-light text-text-muted tabular-nums">
                                        {count(items.length)}
                                    </span>
                                </div>
                                {items.map((hit) => {
                                    const index = rowIndex;
                                    rowIndex += 1;

                                    return (
                                        <HitRow
                                            key={`${hit.kind ?? hit.module}:${hit.id}`}
                                            hit={hit}
                                            query={trimmed}
                                            index={index}
                                            selected={clampedActive === index}
                                            onSelect={() => selectIndex(index)}
                                            onOpen={() => onOpenHit(hit)}
                                        />
                                    );
                                })}
                                {module === 'related' && relatedCount > 3 && (
                                    <Button
                                        variant="ghost"
                                        className="mt-1 w-full text-xs text-text-muted"
                                        aria-expanded={expanded}
                                        onClick={() => {
                                            setExpandedQuery(expanded ? null : trimmed);
                                            inputRef.current?.focus();
                                        }}
                                    >
                                        {expanded
                                            ? t('globalSearch.less')
                                            : t('globalSearch.more', { count: relatedCount - 3 })}
                                    </Button>
                                )}
                            </section>
                        ))
                    )}
                </div>

                {/* Quiet keyboard legend footer on desktop */}
                <div className="hidden items-center justify-between gap-3 border-t border-border/70 bg-text/[0.025] px-5 py-3 text-xs text-text-faint lg:flex">
                    <div className="flex items-center gap-3.5">
                        <span className="inline-flex items-center gap-1.5">
                            <kbd
                                translate="no"
                                className="rounded border border-border/60 bg-surface-raised/70 px-1 py-0.5 font-sans text-[10px] leading-none"
                            >
                                ↑↓
                            </kbd>
                            {t('globalSearch.navigate')}
                        </span>
                        <span className="inline-flex items-center gap-1.5">
                            <kbd
                                translate="no"
                                className="rounded border border-border/60 bg-surface-raised/70 px-1 py-0.5 font-sans text-[10px] leading-none"
                            >
                                ↵
                            </kbd>
                            {t('globalSearch.open')}
                        </span>
                        <span className="inline-flex items-center gap-1.5">
                            <kbd
                                translate="no"
                                className="rounded border border-border/60 bg-surface-raised/70 px-1 py-0.5 font-sans text-[10px] leading-none"
                            >
                                Esc
                            </kbd>
                            {t('close')}
                        </span>
                    </div>
                    {!short && orderedHits.length > 0 && (
                        <span className="tabular-nums">{t('showingCount', { shown: orderedHits.length })}</span>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}

function HitRow({
    hit,
    query,
    index,
    selected,
    onSelect,
    onOpen,
}: {
    hit: SearchHit;
    query: string;
    index: number;
    selected: boolean;
    onSelect: () => void;
    onOpen: () => void;
}) {
    const Icon = moduleIcons[hit.module];

    return (
        <Button
            variant="ghost"
            role="option"
            data-row-index={index}
            aria-selected={selected}
            data-active={selected ? '' : undefined}
            className={cn(
                'spotlight-hit h-auto w-full justify-start gap-3 rounded-xl border-0 px-2.5 py-2 text-start font-normal transition-colors focus-visible:ring-0',
                selected && 'bg-muted/80 text-text',
            )}
            onMouseEnter={onSelect}
            onClick={onOpen}
        >
            <span
                className={cn(
                    'inline-flex size-8 shrink-0 items-center justify-center rounded-xl transition-colors',
                    selected ? 'bg-accent-soft text-accent' : 'bg-surface-raised/70 text-text-muted',
                )}
            >
                {Icon && <Icon aria-hidden={true} className="size-4" strokeWidth={1.85} />}
            </span>
            <span className="grid min-w-0 flex-1 gap-0.5">
                <span className="line-clamp-2 whitespace-normal break-words text-sm leading-snug" dir="auto">
                    <Matched text={hit.title} query={query} />
                </span>
                {hit.excerpt && (
                    <span
                        dir="auto"
                        className="line-clamp-2 whitespace-normal text-start text-xs leading-relaxed text-text-muted"
                    >
                        <Matched text={hit.excerpt} query={query} />
                    </span>
                )}
                {hit.subtitle && (
                    <span className="truncate text-start text-xs font-light text-text-muted">
                        <HitSubtitle text={hit.subtitle} />
                    </span>
                )}
            </span>
            {selected && (
                <CornerDownLeft aria-hidden={true} className="size-3.5 shrink-0 text-text-muted rtl:-scale-x-100" />
            )}
        </Button>
    );
}

function moduleLabel(t: ReturnType<typeof useTranslations<'common'>>, module: string) {
    switch (module) {
        case 'tasks':
            return t('tasks');
        case 'notes':
            return t('notes');
        case 'people':
            return t('people');
        case 'committees':
            return t('committees');
        case 'kpis':
            return t('kpis');
        default:
            return module;
    }
}

export function HitSubtitle({ text }: { text: string }) {
    const date = usePlainDate();

    return <bdi>{/^\d{4}-\d{2}-\d{2}$/u.test(text) ? date(text) : text}</bdi>;
}

// Whole-word highlight so Arabic letter joining is never broken mid-word.
export function Matched({ text, query }: { text: string; query: string }) {
    const at = query ? text.toLocaleLowerCase().indexOf(query.toLocaleLowerCase()) : -1;

    if (at < 0) {
        return <>{text}</>;
    }

    const start = text.slice(0, at).search(/\S*$/u);
    const rest = text.slice(at + query.length).search(/\s|$/u);
    const end = at + query.length + rest;

    return (
        <span className="text-text-muted">
            {text.slice(0, start)}
            <span className="font-semibold text-text">{text.slice(start, end)}</span>
            {text.slice(end)}
        </span>
    );
}
