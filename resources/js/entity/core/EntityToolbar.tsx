import { LayoutGrid, ListChecks, Plus, SlidersHorizontal, Table2, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { useGlide } from '@/components/use-glide';
import { cn } from '@/lib/cn';

import { BackPill, type Back } from './EntityPanel';
import { EntitySearch } from './EntitySearch';
import { useCount } from '@/lib/format';

import type { ListPatch, ListState, SortOption } from './types';
import type { Layout } from './use-layout';

type Props = {
    state: ListState;
    searchLabel: string;
    createLabel: string;
    sorts: SortOption[];
    /** A record is open over the end of the list (EP-B34). */
    covered: boolean;
    change: (patch: ListPatch) => void;
    clear: () => void;
    create: () => void;
    openFilters: () => void;
    /** The module has facets, so Filter is offered at every width and counts the ones in use. */
    facets?: boolean;
    filterFirst?: boolean;
    /** EP-B29: offered where the module declares columns. */
    layout?: { value: Layout; set: (layout: Layout) => void } | undefined;
    /** Offered where the module has a bulk action for selected rows to take. */
    selection?: { selecting: boolean; toggle: () => void } | undefined;
    /** EP-B57: a list opened from a record's "View all" link offers the way back to it. */
    back?: Back | undefined;
    /** The bulk bar, on a line of its own under the controls. */
    children?: ReactNode;
};

/** How many facets are narrowing the list: what the Filter button reports. */
export function facetCount(state: ListState): number {
    return Object.values(state.facets).filter(Boolean).length;
}

/** EP-B33: a sort reorders the list and never shortens it, so it is not among these. */
export function narrowed(state: ListState): boolean {
    return state.q !== '' || state.view !== 'all' || facetCount(state) > 0;
}

// Ported from Enan's EntityToolbar. From 1024 px the bar carries search, the sort and Clear, and
// Create sits at the head of the views rail. Below that it is one row: search, Filter, which opens
// the views and the sort as a sheet, and a round Create (EP-B32).
export function EntityToolbar(props: Props) {
    const { state, searchLabel, sorts, covered, change, clear, create, openFilters, layout, selection } = props;
    const t = useTranslations('common');
    const shown = useCount();
    const count = facetCount(state);
    const filter = (
        <Button
            variant={count > 0 ? 'secondary' : 'outline'}
            // Below 1024 px Filter also holds the views and the sort, so it is always there.
            className={cn('shrink-0 max-lg:rounded-full max-lg:px-2.5', !props.facets && 'lg:hidden')}
            aria-label={count > 0 ? t('filtersActive', { count }) : t('filter')}
            onClick={openFilters}
        >
            <SlidersHorizontal aria-hidden={true} />
            <span className="max-lg:hidden">{t('filter')}</span>
            {count > 0 && <span className="tabular-nums">{shown(count)}</span>}
        </Button>
    );
    const clearButton = !covered && (
        <Button
            variant="ghost"
            size="icon"
            className={cn('shrink-0 max-lg:hidden', !narrowed(state) && 'invisible')}
            aria-label={t('clear')}
            title={t('clear')}
            onClick={clear}
        >
            <X aria-hidden={true} />
        </Button>
    );

    return (
        // EP-B39: the bar wraps, so no control ever sits past the end of the screen.
        <div className="entity-toolbar sticky top-0 z-10 flex min-w-0 flex-wrap items-center gap-2 border-b bg-surface px-3 py-2 lg:py-4 lg:ps-0 lg:pe-6">
            {props.back && <BackPill {...props.back} />}
            <div className="flex min-w-40 flex-1">
                <EntitySearch query={state.q} label={searchLabel} search={(q) => change({ q })} />
            </div>
            {props.filterFirst && filter}
            {!covered && sorts.length > 0 && (
                <div className="max-w-44 min-w-0 max-lg:hidden">
                    <EntitySort state={state} sorts={sorts} change={change} />
                </div>
            )}
            {!covered && layout && <LayoutSwitch {...layout} />}
            {props.filterFirst && clearButton}
            {selection && (
                <Button
                    variant={selection.selecting ? 'secondary' : 'ghost'}
                    size={props.filterFirst ? 'default' : 'icon'}
                    // Selecting is a desktop task; the toggle stays while selecting so the mode can be left.
                    className={cn(
                        'shrink-0',
                        props.filterFirst &&
                            'lg:relative lg:ms-2 lg:before:absolute lg:before:-start-2 lg:before:h-5 lg:before:w-px lg:before:bg-border',
                        (!selection.selecting || covered) && 'max-lg:hidden',
                        covered && 'hidden',
                    )}
                    aria-label={t(selection.selecting ? 'doneSelecting' : 'select')}
                    title={t(selection.selecting ? 'doneSelecting' : 'select')}
                    aria-pressed={selection.selecting}
                    onClick={selection.toggle}
                >
                    <ListChecks aria-hidden={true} />
                    {props.filterFirst && (
                        <span className="max-lg:hidden @max-[42rem]:hidden">
                            {t(selection.selecting ? 'doneSelecting' : 'selectShort')}
                        </span>
                    )}
                </Button>
            )}
            {!props.filterFirst && filter}
            {!props.filterFirst && clearButton}
            <Button
                size="icon"
                className="create-action shrink-0 lg:hidden"
                aria-label={props.createLabel}
                title={props.createLabel}
                onClick={create}
            >
                <Plus className="size-5" strokeWidth={2.25} aria-hidden={true} />
            </Button>
            {props.children}
        </div>
    );
}

/** The list's order: in the bar from 1024 px, and in the filter sheet below it. */
export function EntitySort({ state, sorts, change }: Pick<Props, 'state' | 'sorts' | 'change'>) {
    const t = useTranslations('common');

    return (
        <ChoiceSelect
            label={t('sort')}
            value={state.sort}
            items={sorts.map((option) => ({ value: option.id, text: option.label, label: option.label }))}
            onChange={(sort) => change({ sort })}
        />
    );
}

/** EP-B22: the primary action at the head of the views rail. */
export function RailCreate({ create, label }: { create: () => void; label: string }) {
    return (
        <Button className="create-action mb-2 w-full" onClick={create}>
            <Plus className="size-5" strokeWidth={2.25} aria-hidden={true} />
            <span>{label}</span>
        </Button>
    );
}

// Ported from Enan's EntityLayout (EP-B29): cards or table. Icons alone, because the two
// arrangements are the thing being chosen; both carry their name for assistive technology. It is
// offered from 1024 px only: a table cannot be read on a phone.
function LayoutSwitch({ value, set }: { value: Layout; set: (layout: Layout) => void }) {
    const t = useTranslations('common');
    const options = [
        { id: '' as const, label: t('layoutCards'), Icon: LayoutGrid },
        { id: 'table' as const, label: t('layoutTable'), Icon: Table2 },
    ];
    const glide = useGlide<HTMLDivElement>('[aria-pressed="true"]');

    return (
        <div
            ref={glide.group}
            role="group"
            aria-label={t('layout')}
            className="relative isolate flex shrink-0 rounded-full border p-0.5 max-lg:hidden"
        >
            <span
                ref={glide.pill}
                aria-hidden={true}
                className={cn('glide bg-surface-raised dark:bg-white/15', !glide.gliding && 'hidden')}
            />
            {options.map((option) => (
                <Button
                    key={option.id}
                    variant="ghost"
                    size="icon-sm"
                    aria-label={option.label}
                    title={option.label}
                    aria-pressed={option.id === value}
                    className={cn(
                        'text-text-muted focus-visible:ring-2 focus-visible:ring-inset dark:hover:bg-white/8',
                        option.id === value &&
                            (glide.gliding
                                ? 'text-text hover:bg-transparent dark:hover:bg-transparent'
                                : 'bg-surface-raised text-text dark:bg-white/15 dark:hover:bg-white/15'),
                    )}
                    onClick={() => set(option.id)}
                >
                    <option.Icon className="size-4" aria-hidden={true} />
                </Button>
            ))}
        </div>
    );
}
