import {
    Clock,
    ExternalLink,
    History,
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
    highlights?: string[];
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

function hitKey(hit: SearchHit) {
    return `${hit.kind ?? hit.module}:${hit.id}`;
}

type PaletteProps = {
    compact?: boolean;
    open: boolean;
    /** Where focus goes when the palette closes; it has no trigger of its own. */
    returnFocus?: RefObject<HTMLElement | null>;
    query: string;
    pending: boolean;
    hits: SearchHit[];
    recent?: SearchHit[];
    unavailable: string[];
    scope: SearchScope | null;
    onOpenChange: (open: boolean) => void;
    onQueryChange: (query: string) => void;
    onOpenHit: (hit: SearchHit) => void;
    onOpenHitInNewTab?: (hit: SearchHit) => void;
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
    hits,
    recent = [],
    unavailable,
    scope,
    onOpenChange,
    onQueryChange,
    onOpenHit,
    onOpenHitInNewTab,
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
    const [expandedQuery, setExpandedQuery] = useState<string | null>(null);
    const expanded = expandedQuery === trimmed;

    // SEARCH-B28: narrow the loaded results to one module without another request.
    const [filter, setFilter] = useState<{ query: string; module: string } | null>(null);
    const modules = useMemo(() => [...new Set(hits.map((hit) => hit.module))], [hits]);
    const activeModule = filter?.query === trimmed && modules.includes(filter.module) ? filter.module : null;
    const visibleHits = useMemo(
        () => (activeModule ? hits.filter((hit) => hit.module === activeModule) : hits),
        [hits, activeModule],
    );

    const direct = visibleHits.filter((hit) => !hit.related);
    const related = visibleHits.filter((hit) => hit.related);
    const groups: [string, SearchHit[]][] = [
        ['best', direct],
        ['related', expanded ? related : related.slice(0, 3)],
    ];
    const orderedHits = showingRecent ? recent : groups.flatMap(([, items]) => items);
    const rowKeys = orderedHits.map(hitKey);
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

    const selectedKey = rowKeys[clampedActive];
    const selectedHit = orderedHits[clampedActive];

    function chooseModule(module: string | null) {
        setFilter(module ? { query: trimmed, module } : null);
        setSelection({ query: trimmed, key: null });
        lastActiveRef.current = { query: trimmed, key: null };
        inputRef.current?.focus();
    }

    useEffect(() => {
        if (!open) {
            if (trimmed) return;
            setFilter(null);
            setExpandedQuery(null);
            setSelection({ query: '', key: null });
            lastActiveRef.current = { query: '', key: null };
            return;
        }
        lastActiveRef.current = { query: trimmed, key: selectedKey ?? preferredKey };
    }, [open, trimmed, selectedKey, preferredKey]);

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
        setFilter(null);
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
        if (event.nativeEvent.isComposing) return;
        if (totalRows === 0) {
            return;
        }
        const modifier = event.metaKey || event.ctrlKey;
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            selectIndex((clampedActive + 1) % totalRows);
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            selectIndex(clampedActive < 0 ? totalRows - 1 : (clampedActive - 1 + totalRows) % totalRows);
        } else if (event.key === 'Enter' && clampedActive >= 0) {
            event.preventDefault();
            if (selectedHit && modifier && onOpenHitInNewTab) {
                onOpenHitInNewTab(selectedHit);
            } else if (selectedHit) {
                onOpenHit(selectedHit);
            }
        }
    }

    function result(hit: SearchHit) {
        const index = orderedHits.indexOf(hit);
        return (
            <HitRow
                key={hitKey(hit)}
                hit={hit}
                query={trimmed}
                past={showingRecent}
                index={index}
                selected={clampedActive === index}
                onSelect={() => selectIndex(index)}
                onOpen={() => onOpenHit(hit)}
                onNewTab={onOpenHitInNewTab && (() => onOpenHitInNewTab(hit))}
            />
        );
    }

    return (
        <Dialog open={open} onOpenChange={handleOpenChange}>
            <DialogContent
                sheet={true}
                closeLabel={null}
                finalFocus={returnFocus ?? true}
                className="search-palette flex max-h-[90dvh] flex-col gap-0 overflow-hidden rounded-t-[24px] p-0 pb-[env(safe-area-inset-bottom)] lg:top-[12dvh] lg:max-h-[84dvh] lg:max-w-[700px] lg:translate-y-0 lg:rounded-[24px] lg:pb-0"
            >
                <DialogTitle className="sr-only">{t('search')}</DialogTitle>
                <DialogDescription className="sr-only">{t('globalSearch.description')}</DialogDescription>

                {/* Spotlight input bar */}
                <div className="flex items-center gap-3 px-5 py-1 ltr:[&_input]:text-left rtl:[&_input]:text-right">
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

                <div aria-hidden={true} className="mx-5 h-px shrink-0 bg-border" />

                {!short && modules.length > 1 && (
                    <div
                        role="group"
                        aria-label={t('filter')}
                        className="flex items-center shrink-0 gap-3 overflow-x-auto px-4 border-b border-border lg:gap-5 lg:px-6"
                    >
                        <FilterChip
                            label={t('all')}
                            count={count(hits.length)}
                            pressed={activeModule === null}
                            onClick={() => chooseModule(null)}
                        />
                        {modules.map((module) => (
                            <FilterChip
                                key={module}
                                label={moduleLabel(t, module)}
                                count={count(hits.filter((hit) => hit.module === module).length)}
                                pressed={activeModule === module}
                                onClick={() => chooseModule(module)}
                            />
                        ))}
                    </div>
                )}

                <div
                    ref={listRef}
                    className="min-h-0 max-h-[68dvh] overflow-y-auto overscroll-contain px-2.5 py-2 lg:max-h-[60dvh]"
                    role="group"
                    aria-label={t('search')}
                >
                    {scope && !short && (
                        <Button variant="ghost" className="w-full justify-start text-xs font-medium" onClick={onScope}>
                            <Search aria-hidden />
                            <span className="truncate">
                                {t('globalSearch.scope', { module: scope.label, query: trimmed })}
                            </span>
                        </Button>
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
                            {recent.map(result)}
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
                        groups.map(
                            ([module, items]) =>
                                items.length > 0 && (
                                    <section key={module} className="mb-2 last:mb-0">
                                        <h2 className="mx-3 mt-2 mb-1 flex items-center gap-3 text-xs font-semibold ltr:tracking-wider text-text-muted uppercase after:h-px after:flex-1 after:bg-border/60">
                                            {module === 'related' ? t('globalSearch.related') : t('globalSearch.best')}
                                        </h2>
                                        {items.map(result)}
                                        {module === 'related' && related.length > 3 && (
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
                                                    : t('globalSearch.more', { count: related.length - 3 })}
                                            </Button>
                                        )}
                                    </section>
                                ),
                        )
                    )}
                </div>

                <span aria-live="polite" className="sr-only">
                    {selectedHit && t('globalSearch.openResult', { title: selectedHit.title })}
                </span>
                <div className="hidden shrink-0 items-center justify-between gap-3 border-t border-border/70 bg-text/[0.025] px-5 py-3 text-xs text-text-faint lg:flex">
                    <div className="flex items-center gap-3.5">
                        <Shortcut keys="↑↓" label={t('globalSearch.navigate')} />
                        <Shortcut keys="↵" label={t('globalSearch.open')} />
                        {onOpenHitInNewTab && selectedHit && (
                            <Shortcut keys="Ctrl / ⌘ ↵" label={t('globalSearch.newTab')} />
                        )}
                    </div>
                    {!short && orderedHits.length > 0 && (
                        <span className="tabular-nums">{t('showingCount', { shown: orderedHits.length })}</span>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}

function Shortcut({ keys, label }: { keys: string; label: string }) {
    return (
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
            <kbd
                translate="no"
                dir="ltr"
                className="rounded border border-border/60 bg-surface-raised/70 px-1 py-0.5 font-sans text-[10px] leading-none"
            >
                {keys}
            </kbd>
            {label}
        </span>
    );
}

function FilterChip({
    label,
    count,
    pressed,
    onClick,
}: {
    label: string;
    count: string;
    pressed: boolean;
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            aria-pressed={pressed}
            className={cn(
                'inline-flex min-h-11 shrink-0 items-center gap-1.5 border-b-2 px-0.5 text-xs font-medium focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring lg:min-h-12 lg:text-sm',
                pressed ? 'border-accent text-accent' : 'border-transparent text-text-muted hover:text-text',
            )}
            onClick={onClick}
        >
            {label}
            <span className="text-xs tabular-nums opacity-80">{count}</span>
        </button>
    );
}

function HitRow({
    hit,
    query,
    past,
    index,
    selected,
    onSelect,
    onOpen,
    onNewTab,
}: {
    hit: SearchHit;
    query: string;
    past: boolean;
    index: number;
    selected: boolean;
    onSelect: () => void;
    onOpen: () => void;
    onNewTab?: () => void;
}) {
    const t = useTranslations('common');
    const matches = useMemo(() => searchMatches(query, hit.highlights), [query, hit.highlights]);
    const type = resultType(t, hit.kind ?? hit.module);
    return (
        <div
            data-row-index={index}
            data-active={selected ? '' : undefined}
            onMouseEnter={onSelect}
            onFocus={onSelect}
            className={cn(
                'spotlight-hit group flex items-center rounded-xl border border-transparent pe-1',
                selected && 'border-accent/30 bg-accent-soft',
            )}
        >
            <Button
                variant="ghost"
                aria-current={selected}
                aria-label={t('globalSearch.openResult', { title: hit.title })}
                aria-description={[type.label, hit.subtitle, hit.excerpt].filter(Boolean).join(' · ')}
                className="h-auto min-h-12 min-w-0 flex-1 shrink justify-start gap-3 ps-2 pe-1 py-3 text-start font-normal hover:bg-transparent focus-visible:ring-inset dark:hover:bg-transparent lg:ps-3 lg:pe-2"
                onClick={(event) => {
                    onSelect();
                    if (onNewTab && (event.metaKey || event.ctrlKey)) onNewTab();
                    else onOpen();
                }}
                onAuxClick={(event) => event.button === 1 && onNewTab?.()}
            >
                {past && <History aria-hidden className="size-4 text-text-muted" />}
                <span className="grid min-w-0 flex-1 grid-cols-1 gap-0.5">
                    <span
                        className={cn(
                            'line-clamp-2 whitespace-normal break-words text-[0.9375rem] leading-snug',
                            past && !selected ? 'font-normal text-text-muted' : 'font-medium text-text',
                        )}
                    >
                        <bdi>
                            <Matched text={hit.title} matches={matches} />
                        </bdi>
                    </span>
                    {hit.excerpt && (
                        <span className="line-clamp-2 whitespace-normal break-words text-[0.8125rem] leading-relaxed text-text-muted">
                            <bdi>
                                <Matched text={hit.excerpt} matches={matches} />
                            </bdi>
                        </span>
                    )}
                    {hit.subtitle && (
                        <span className="truncate text-xs text-text-muted [&_mark]:bg-transparent! [&_mark]:px-0 [&_mark]:font-semibold">
                            <HitSubtitle text={hit.subtitle} matches={matches} />
                        </span>
                    )}
                </span>
                <span
                    className={cn(
                        'shrink-0 whitespace-nowrap rounded-full px-2.5 py-1 text-xs font-medium leading-4 rtl:text-meta',
                        type.color,
                    )}
                >
                    {type.label}
                </span>
            </Button>
            {onNewTab && (
                <Button
                    variant="ghost"
                    size="icon"
                    className={cn(
                        'size-11 pointer-fine:size-9',
                        selected
                            ? 'text-accent'
                            : 'pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 pointer-fine:group-focus-within:opacity-100',
                    )}
                    aria-label={t('globalSearch.newTabResult', { title: hit.title })}
                    title={t('globalSearch.newTab')}
                    onClick={onNewTab}
                >
                    <ExternalLink aria-hidden />
                </Button>
            )}
        </div>
    );
}

function resultType(t: ReturnType<typeof useTranslations<'common'>>, kind: string) {
    switch (kind) {
        case 'tasks':
            return {
                label: t('globalSearch.types.tasks'),
                color: 'bg-sky-500/10 text-sky-900 dark:text-sky-200',
            };
        case 'notes':
            return {
                label: t('globalSearch.types.notes'),
                color: 'bg-violet-500/10 text-violet-900 dark:text-violet-200',
            };
        case 'kpis':
            return {
                label: t('globalSearch.types.kpis'),
                color: 'bg-emerald-500/10 text-emerald-900 dark:text-emerald-200',
            };
        case 'people':
            return {
                label: t('globalSearch.types.people'),
                color: 'bg-rose-500/10 text-rose-900 dark:text-rose-200',
            };
        case 'committees':
            return {
                label: t('globalSearch.types.committees'),
                color: 'bg-amber-500/10 text-amber-900 dark:text-amber-200',
            };
        case 'decisions':
            return {
                label: t('globalSearch.types.decisions'),
                color: 'bg-indigo-500/10 text-indigo-900 dark:text-indigo-200',
            };
        default:
            return { label: kind, color: 'bg-surface-raised text-text' };
    }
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

function HitSubtitle({ text, matches }: MatchProps) {
    const date = usePlainDate();
    return <bdi>{/^\d{4}-\d{2}-\d{2}$/u.test(text) ? date(text) : <Matched text={text} matches={matches} />}</bdi>;
}

// Alias and vector hits have no word alignment. These groups only annotate visible
// equivalents across scripts. They never add results or influence ordering.
const equivalents = [
    ['employee employees staff', 'موظف موظفين موظفون موظفة موظفات'],
    ['training', 'تدريب'],
    ['survey surveys', 'استبيان استبيانات'],
    ['satisfaction', 'رضا'],
    ['budget budgets', 'ميزانية ميزانيات'],
    ['contract contracts', 'عقد عقود'],
    ['renew renewal renewals', 'تجديد'],
    ['committee committees', 'لجنة لجان'],
    ['performance', 'اداء'],
    ['indicator indicators kpi kpis', 'مؤشر مؤشرات'],
    ['task tasks', 'مهمة مهام'],
    ['note notes', 'ملاحظة ملاحظات'],
    ['decision decisions', 'قرار قرارات'],
    ['project projects', 'مشروع مشاريع'],
    ['development', 'تطوير'],
    ['maintenance', 'صيانة'],
    ['facility facilities', 'مرفق مرافق'],
] as const;

const translations = new Map<string, string[]>();
for (const [en, ar] of equivalents) {
    const english = en.split(' ');
    const arabic = ar.split(' ');
    for (const word of english) translations.set(word, arabic);
    for (const word of arabic) translations.set(word, english);
}

function normalizeWord(text: string) {
    return text
        .normalize('NFKC')
        .toLowerCase()
        .replace(/\u0640|[\u064b-\u065f]|[\u066a-\u0670]/gu, '')
        .replace(/[أإآٱ]/gu, 'ا')
        .replace(/ى/gu, 'ي')
        .replace(/[٠-٩۰-۹]/gu, (digit) => String(digit.charCodeAt(0) & 15));
}

function withoutArticle(word: string) {
    return word.replace(/^(?:[وف]?[بك]?ال|[وف]?لل)(?=\p{Script=Arabic}{3})/u, '');
}

function searchMatches(query: string, highlights: string[] = []) {
    const normalized = normalizeWord(query);
    const typed = normalized.split(/\s+/u).filter(Boolean);
    const longer = typed.filter((term) => term.length > 1);
    const literal = longer.length ? longer : typed;
    const translated = new Set<string>();
    for (const word of normalized.match(/[\p{L}\p{N}]+/gu) ?? []) {
        for (const term of translations.get(withoutArticle(word)) ?? []) translated.add(term);
    }
    const visible = new Set(highlights);
    return (text: string) => {
        const word = normalizeWord(text);
        return (
            literal.some((term) => word.includes(term)) ||
            !!word.match(/[\p{L}\p{N}]+/gu)?.some((part) => visible.has(part) || translated.has(withoutArticle(part)))
        );
    };
}

type MatchProps = { text: string; matches: (word: string) => boolean };

// Compare normalized forms, but render the original whole words to preserve Arabic joining.
function Matched({ text, matches }: MatchProps) {
    return text.split(/(\s+)/u).map((word, index) =>
        index % 2 === 0 && word && matches(word) ? (
            <mark
                key={index}
                className="rounded-[0.3em] bg-accent/20 box-decoration-clone px-[0.2em] font-semibold text-accent"
            >
                {word}
            </mark>
        ) : (
            word
        ),
    );
}
