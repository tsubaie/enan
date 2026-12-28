import { ListChecks, Plus, SlidersHorizontal } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { cn } from '@/lib/cn';

import { BackPill, type Back } from './EntityPanel';
import { EntitySearch } from './EntitySearch';
import { useCount } from '@/lib/format';

import type { ListPatch, ListState, SortOption } from './types';

type Props = {
    state: ListState;
    searchLabel: string;
    createLabel: string;
    sorts: SortOption[];
    /** A record is open over the end of the list (EP-B34). */
    covered: boolean;
    change: (patch: ListPatch) => void;
    create: () => void;
    openFilters: () => void;
    /** The module has facets, so Filter is offered at every width and counts the ones in use. */
    facets?: boolean;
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

/** EP-B58: as wide as the longest of its labels, whichever one it shows, so a choice moves nothing beside it. */
function Steady({ labels, className, children }: { labels: string[]; className?: string; children: ReactNode }) {
    return (
        <span
            data-labels={labels.join('\n')}
            className={cn(
                'inline-grid before:invisible before:h-0 before:overflow-hidden before:text-sm before:font-medium before:whitespace-pre before:content-[attr(data-labels)]',
                className,
            )}
        >
            {children}
        </span>
    );
}

// Ported from Enan's EntityToolbar. From 1024 px the bar carries search, Filter and the sort, and
// Create sits at the head of the views rail. Below that it is one row: search, Filter, which opens
// the views and the sort as a sheet, and a round Create (EP-B32).
export function EntityToolbar(props: Props) {
    const { state, searchLabel, sorts, covered, change, create, openFilters, selection } = props;
    const t = useTranslations('common');
    const shown = useCount();
    const count = facetCount(state);
    const filter = (
        <Button
            variant={count > 0 ? 'secondary' : 'outline'}
            // Below 1024 px Filter also holds the views and the sort, so it is always there.
            className={cn('relative shrink-0 max-lg:px-2.5', !props.facets && 'lg:hidden')}
            aria-label={count > 0 ? t('filtersActive', { count }) : t('filter')}
            onClick={openFilters}
        >
            <SlidersHorizontal aria-hidden={true} />
            <span className="max-lg:hidden">{t('filter')}</span>
            {count > 0 && (
                <span className="absolute -end-1 -top-1 grid h-[1.125rem] min-w-[1.125rem] place-items-center rounded-full bg-accent px-1 text-[0.6875rem] leading-none font-semibold text-on-accent tabular-nums">
                    {shown(count)}
                </span>
            )}
        </Button>
    );
    // The view stays: the rail beside the list says which one it is, and leaving it is a choice made there.
    const reset = () =>
        change({ q: '', facets: Object.fromEntries(Object.keys(state.facets).map((key) => [key, ''])) });

    return (
        // EP-B39: the bar wraps, so no control ever sits past the end of the screen.
        <div className="entity-toolbar sticky top-0 z-10 flex min-w-0 flex-wrap items-center gap-2 border-b bg-surface px-3 py-2 lg:py-4 lg:ps-0 lg:pe-6">
            {props.back && <BackPill {...props.back} />}
            <div className="flex min-w-40 flex-1">
                <EntitySearch
                    query={state.q}
                    label={searchLabel}
                    search={(q) => change({ q })}
                    clear={reset}
                    narrowed={count > 0}
                />
            </div>
            {filter}
            {!covered && sorts.length > 0 && (
                <Steady
                    labels={sorts.map((option) => option.label)}
                    className="max-w-44 min-w-0 before:ps-3 before:pe-9 max-lg:hidden [&>[data-slot=select-trigger]]:w-full"
                >
                    <EntitySort state={state} sorts={sorts} change={change} />
                </Steady>
            )}
            {selection && (
                <Button
                    variant={selection.selecting ? 'secondary' : 'ghost'}
                    size="default"
                    // Selecting is a desktop task; the toggle stays while selecting so the mode can be left.
                    className={cn(
                        'shrink-0',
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

                    <Steady
                        labels={[t('selectShort'), t('doneShort')]}
                        className="text-center max-lg:hidden @max-[42rem]:hidden"
                    >
                        {t(selection.selecting ? 'doneShort' : 'selectShort')}
                    </Steady>
                </Button>
            )}
            <Button
                size="icon"
                className="create-action shrink-0 lg:hidden"
                aria-label={props.createLabel}
                title={props.createLabel}
                onClick={create}
            >
                <Plus aria-hidden={true} />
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
            <Plus aria-hidden={true} />
            <span>{label}</span>
        </Button>
    );
}
