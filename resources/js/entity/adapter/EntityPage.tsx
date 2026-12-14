import type { InfiniteScrollRef } from '@inertiajs/core';
import { Head, InfiniteScroll, router, usePage } from '@inertiajs/react';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Segmented } from '@/components/Segmented';
import { ShowMore } from '@/components/ShowMore';
import { ShellTitle, useShellPoll } from '@/layouts/AppShell';
import { useGlobalSearch, useSearchScope } from '@/layouts/search-palette';

import { EntityBulkBar } from '../core/EntityBulkBar';
import { EntityUnsavedDialog } from '../core/EntityDialogs';
import { EntityActivity } from '../core/EntityActivity';
import { EntityFooter, EntityUpdated } from '../core/EntityFooter';
import { EntityList, type EmptyCopy } from '../core/EntityList';
import { EntityPanel } from '../core/EntityPanel';
import {
    EntityDetailSkeleton,
    EntityListSkeleton,
    EntityLoadFailed,
    EntityNotFound,
    EntityOutside,
} from '../core/EntityStates';
import { EntityFacets } from '../core/EntityFacets';
import { EntitySurface } from '../core/EntitySurface';
import { EntityTable } from '../core/EntityTable';
import { EntitySort, EntityToolbar, RailCreate, facetCount, narrowed } from '../core/EntityToolbar';
import { EntityViewSummary, EntityViews } from '../core/EntityViews';
import type {
    BulkAction,
    Column,
    CreateApi,
    Entity,
    Facet,
    Group,
    RecordApi,
    Revised,
    SortOption,
    View,
} from '../core/types';
import { panelKey, readReturn } from '../core/url-state';
import { useSelection } from '../core/use-selection';
import { useStaleList } from './stale-list';
import { useBreakpoint } from './useBreakpoint';
import { useBulkRemove } from './useBulkRemove';
import { useLayout } from './useLayout';
import { useListState, type AppliedFilters } from './useListState';
import { useReturnLabel } from './useReturnTo';
import { useNeighbours } from './useNeighbours';
import { usePanelState } from './usePanelState';
import { useRecord, type Leave } from './useRecord';

type Props<T extends Entity, D extends Revised, P> = {
    /** Names the module where the reader's layout choice is remembered. */
    module: string;
    title: string;
    /** The name of the page prop that holds the list, which "Show more" reloads. */
    listProp: string;
    items: T[];
    detail: D | null;
    views: View[];
    /** How many records each view holds under the current search. */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The orders the reader can choose; the first is the module's own. */
    sorts: SortOption[];
    /** EP-B15: what the list says before its first record. */
    empty?: EmptyCopy;
    /** EP-B41: the search field's name, such as "Search tasks". */
    searchLabel: string;
    /** The heading a row is listed under while the list is in the module's own order (EP-B14). */
    group?: (item: T) => Group | null;
    /** EP-B14: the sorts that order rows inside their groups, so the headings stay. */
    groupedSorts?: string[];
    /** Where a new record is posted; a record is saved and deleted at its id under it. */
    storeUrl: string;
    /** EP-B36a: what the Undo toast says. It names the kind of record, not its title. */
    deletedMessage: string;
    name: (record: D | T) => string;
    row: (item: T) => ReactNode;
    /** A row's own control, such as a completion toggle, outside the button that opens it (EP-B20). */
    rowAction?: (item: T) => ReactNode;
    /** EP-B27: the rows are tiles in a grid instead of cards in a column. */
    tiles?: boolean;
    /** EP-B46: a row's own controls in its end corner, such as its two move buttons. */
    rowCorner?: ((item: T) => ReactNode) | undefined;
    /**
     * EP-B28: the reading the whole list is taken under, as the list's header. It rewrites every
     * row and shortens none, so it is not a filter; `key` is its key in the address, and `aside`
     * sits at the end of its line.
     */
    mode?: { key: string; label: string; options: { value: string; label: string }[]; aside?: ReactNode };
    /** How many rows the first page holds, so a refresh knows whether it would drop loaded ones. */
    pageSize?: number;
    /** EP-B29: declaring columns offers the table layout. */
    columns?: Column<T>[];
    /**
     * Offers "Move to trash" for selected rows: where the operation is posted, and what its Undo
     * toast says. Left out in a view whose rows are already in the trash.
     */
    bulkRemove?: { url: string; message: string } | undefined;
    /** TASKS-B05: what else the list can be narrowed by, behind the Filter button. */
    facets?: Facet[];
    /** The module's own bulk actions. */
    bulkActions?: BulkAction<T>[];
    record: (record: D, api: RecordApi<P>) => ReactNode;
    /** Quick controls in the record's bar, beside the menu. */
    recordActions?: (record: D, api: RecordApi<P>) => ReactNode;
    /** EP-B50: the module's own entries in the record's menu, such as archiving a note. */
    recordMenu?: (record: D, api: RecordApi<P>) => ReactNode;
    /** A record that is read, not edited: edits still waiting when it turns out so are dropped (EP-B10). */
    readOnly?: (record: D) => boolean;
    createForm: (api: CreateApi) => ReactNode;
};

// The one place a module's list + detail page meets Inertia. A module's page hands over its props
// and renderers and writes no address, breakpoint or visit code of its own (EP-A01).
export function EntityPage<T extends Entity, D extends Revised, P extends object>(props: Props<T, D, P>) {
    const t = useTranslations('common');
    const createLabel = props.empty?.action ?? t('create');
    const desktop = useBreakpoint();
    const moves = usePanelState('detail');
    const page = usePage();
    const back = readReturn(page.url);
    const facets = props.facets ?? [];
    const lists = useListState(props.listProp, props.filters, [
        ...facets.map((facet) => facet.key),
        ...(props.mode ? [props.mode.key] : []),
    ]);
    // EP-B11: every way off the open record goes through its guard, which waits for a pending save.
    const guard = useRef<Leave>(passthrough);
    const guarded =
        <A extends unknown[]>(action: (...args: A) => void) =>
        (...args: A) =>
            guard.current(() => action(...args));
    const panel = {
        ...moves,
        open: guarded(moves.open),
        create: guarded(moves.create),
        close: guarded(moves.close),
    };
    const chosen = useSelection(props.items.map((item) => item.id));
    // EP-B01: a different list is a different set of rows, so the selection does not follow it.
    const fresh =
        <A extends unknown[]>(action: (...args: A) => void) =>
        (...args: A) => {
            chosen.clear();
            action(...args);
        };
    const list = {
        ...lists,
        change: guarded(fresh(lists.change)),
        clear: guarded(fresh(lists.clear)),
        showAll: guarded(lists.showAll),
    };
    const create = { action: props.storeUrl, cancel: moves.close };

    useStaleList(props.listProp);
    useRefresh(props.listProp, props.items.length <= (props.pageSize ?? 0));
    useSearchScope(props.title, (q) => list.change({ q }));
    const globalSearch = useGlobalSearch();

    const scroll = useRef<InfiniteScrollRef>(null);
    const move = useNeighbours(props.items, moves.state.panel, panel.open, scroll);
    const bulkActions = useBulkActions(props);
    const selectable = bulkActions.length > 0;
    const layouts = useLayout(props.module);
    // A table cannot be read on a phone, whatever the address or the last choice says.
    const table = desktop && props.columns !== undefined && layouts.layout === 'table';
    const selection = selectable && chosen.selecting ? chosen : undefined;

    const [filtersOpen, setFiltersOpen] = useState(false);
    const { state } = panel;
    // EP-B57: with no record open, the way back belongs to the list.
    const listBackLabel = useReturnLabel(panelKey(state) === null ? back : null);
    const listBack = back && listBackLabel ? { label: listBackLabel, go: () => router.visit(back.href) } : undefined;
    const detail = props.detail && props.detail.id === state.panel ? props.detail : null;
    const total = props.counts[list.state.view];
    // EP-B15: a module that holds nothing under any view is new, whichever view it opens on.
    const vacant =
        list.state.q === '' && facetCount(list.state) === 0 && Object.values(props.counts).every((n) => n === 0);
    // EP-B14: an order the reader chose turns the headings off, unless it orders rows inside their groups.
    const grouped = !list.state.sort || (props.groupedSorts ?? []).includes(list.state.sort);

    const views = {
        views: props.views,
        counts: props.counts,
        current: list.state.view,
        choose: (view: string) => {
            setFiltersOpen(false);
            list.change({ view });
        },
    };

    return (
        <>
            <Head title={props.title} />
            <ShellTitle
                after={
                    // EP-B35: the rail says the same thing wherever it is showing.
                    !desktop && <EntityViewSummary {...views} open={() => setFiltersOpen(true)} />
                }
            >
                {props.title}
            </ShellTitle>
            <EntitySurface
                module={props.module}
                panel={panelKey(state)}
                desktop={desktop}
                close={panel.close}
                rows={props.items.length}
                create={panel.create}
                clear={list.clear}
                narrowed={narrowed(list.state)}
                move={move}
                selection={
                    selectable
                        ? { ...chosen, count: chosen.selected.length, toggle: (id: string) => chosen.toggle(id) }
                        : undefined
                }
                rail={
                    <>
                        <RailCreate create={panel.create} label={createLabel} />
                        <EntityViews {...views} />
                    </>
                }
                toolbar={
                    <>
                        <EntityToolbar
                            filterFirst={props.module === 'tasks'}
                            state={list.state}
                            createLabel={createLabel}
                            searchLabel={props.searchLabel}
                            sorts={props.sorts}
                            covered={panelKey(state) !== null}
                            change={list.change}
                            clear={list.clear}
                            create={panel.create}
                            openFilters={() => setFiltersOpen(true)}
                            facets={facets.length > 0}
                            back={panelKey(state) === null ? listBack : undefined}
                            layout={props.columns ? { value: layouts.layout, set: layouts.setLayout } : undefined}
                            selection={
                                selectable
                                    ? {
                                          selecting: chosen.selecting,
                                          toggle: chosen.selecting ? chosen.clear : chosen.start,
                                      }
                                    : undefined
                            }
                        >
                            {selection && selection.selected.length > 0 && (
                                <EntityBulkBar
                                    items={props.items.filter((item) => selection.selected.includes(item.id))}
                                    actions={bulkActions}
                                    clear={chosen.clear}
                                />
                            )}
                        </EntityToolbar>
                    </>
                }
                list={
                    <>
                        {/* EP-B28: with no rows there is nothing to take a reading of. */}
                        {props.mode && !vacant && (
                            <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-2 px-3 pt-1 pb-2">
                                <Segmented
                                    label={props.mode.label}
                                    value={list.state.facets[props.mode.key] ?? ''}
                                    options={props.mode.options}
                                    className="p-1 [&_label]:h-9 [&_label]:px-5 [&_label]:text-sm"
                                    onChange={(value) => list.change({ facets: { [props.mode?.key ?? '']: value } })}
                                />
                                {props.mode.aside}
                            </div>
                        )}
                        {detail && !list.pending && !props.items.some((item) => item.id === detail.id) && (
                            <EntityOutside showAll={list.showAll} />
                        )}
                        {list.retry ? (
                            // EP-B16: a list that did not load says so where the rows would be.
                            <div className="px-3 py-6 @lg:ps-0 @lg:pe-6">
                                <ErrorPanel action={{ label: t('retry'), run: list.retry }}>{t('error')}</ErrorPanel>
                            </div>
                        ) : list.pending ? (
                            <EntityListSkeleton />
                        ) : (
                            <InfiniteScroll
                                ref={scroll}
                                data={props.listProp}
                                manual={true}
                                preserveUrl={true}
                                next={({ loading, fetch, hasMore }) =>
                                    hasMore && (
                                        <ShowMore
                                            shown={props.items.length}
                                            total={total}
                                            pending={loading}
                                            onMore={fetch}
                                        />
                                    )
                                }
                            >
                                {table && props.columns && props.items.length > 0 ? (
                                    <EntityTable
                                        title={props.title}
                                        items={props.items}
                                        columns={props.columns}
                                        current={state.panel}
                                        sort={list.state.sort}
                                        changeSort={(sort) => list.change({ sort })}
                                        group={grouped ? props.group : undefined}
                                        partial={total !== undefined && props.items.length < total}
                                        pending={list.pending}
                                        selection={selection}
                                        lead={props.rowAction}
                                        name={props.name}
                                        open={panel.open}
                                    />
                                ) : (
                                    <EntityList
                                        items={props.items}
                                        current={state.panel}
                                        row={props.row}
                                        lead={props.rowAction}
                                        tiles={props.tiles}
                                        corner={props.rowCorner}
                                        group={grouped ? props.group : undefined}
                                        partial={total !== undefined && props.items.length < total}
                                        narrowed={narrowed(list.state) && !vacant}
                                        pending={list.pending}
                                        selection={selection}
                                        name={props.name}
                                        open={panel.open}
                                        create={panel.create}
                                        clear={list.clear}
                                        searchEverywhere={
                                            list.state.q.trim() && globalSearch
                                                ? () => globalSearch.open(list.state.q.trim())
                                                : undefined
                                        }
                                        empty={props.empty}
                                    />
                                )}
                            </InfiniteScroll>
                        )}
                    </>
                }
            >
                {state.creating ? (
                    props.createForm(create)
                ) : detail ? (
                    <RecordPanel<D, P>
                        // Restoring swaps the read-only record for the editable one, so it starts afresh.
                        key={`${detail.id}:${detail.deleted_at ? 'trash' : 'live'}`}
                        record={detail}
                        name={props.name(detail)}
                        listProp={props.listProp}
                        url={`${props.storeUrl}/${detail.id}`}
                        deletedMessage={props.deletedMessage}
                        close={moves.close}
                        back={back}
                        guard={guard}
                        readOnly={props.readOnly}
                        render={props.record}
                        actions={props.recordActions}
                        menu={props.recordMenu}
                    />
                ) : panel.loading ? (
                    <EntityDetailSkeleton />
                ) : panel.retry ? (
                    <EntityLoadFailed retry={panel.retry} close={panel.close} />
                ) : (
                    <EntityNotFound close={panel.close} />
                )}
            </EntitySurface>
            {/* Below 1024 px the views and the sort are a sheet behind the Filter button (EP-B32). */}
            <Dialog open={filtersOpen && (!desktop || facets.length > 0)} onOpenChange={setFiltersOpen}>
                <DialogContent
                    data-module={props.module}
                    sheet={!desktop}
                    closeLabel={t('close')}
                    className="max-h-[85dvh] overflow-y-auto"
                >
                    <DialogTitle>{t('filter')}</DialogTitle>
                    <DialogDescription>{t('filterDescription')}</DialogDescription>
                    {/* From 1024 px the views are in the rail and the sort is in the bar. */}
                    {!desktop && <EntityViews {...views} />}
                    <EntityFacets
                        facets={facets}
                        values={list.state.facets}
                        change={(key, value) => list.change({ facets: { [key]: value } })}
                    />
                    {!desktop && props.sorts.length > 0 && (
                        <EntitySort state={list.state} sorts={props.sorts} change={list.change} />
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
}

// The bar's actions: the module's own, then the framework's "Move to trash" where the module offers it.
function useBulkActions<T extends Entity>(
    props: Pick<Props<T, Revised, unknown>, 'bulkRemove' | 'bulkActions' | 'listProp'>,
): BulkAction<T>[] {
    const t = useTranslations('common');
    const remove = useBulkRemove({
        url: props.bulkRemove?.url ?? '',
        listProp: props.listProp,
        toast: { message: props.bulkRemove?.message ?? '', undo: t('undo'), failed: t('undoFailed') },
    });

    if (!props.bulkRemove) {
        return props.bulkActions ?? [];
    }

    return [
        ...(props.bulkActions ?? []),
        {
            id: 'trash',
            label: t('delete'),
            // EP-B36a: reversible, so it runs on the press, as a single delete does.
            run: (items) => remove(items.map((item) => item.id)),
        },
    ];
}

// EP-B18: the counts refresh every 60 seconds while the page is visible, and the rows with them
// while only the first page is loaded: asking for the list again starts it from its first page, which
// would take away rows the reader asked for with "Show more".
function useRefresh(listProp: string, firstPageOnly: boolean) {
    const contribute = useCallback(
        () => (firstPageOnly ? { only: [listProp, 'counts'], reset: [listProp] } : { only: ['counts'] }),
        [listProp, firstPageOnly],
    );

    useShellPoll(contribute);
}

type RecordProps<D extends Revised, P extends object> = {
    record: D;
    name: string;
    listProp: string;
    url: string;
    deletedMessage: string;
    close: () => void;
    /** EP-B57: the record this one was opened from. */
    back: ReturnType<typeof readReturn>;
    /** Hands the page the way to leave this record without losing a save (EP-B11). */
    guard: { current: Leave };
    readOnly?: ((record: D) => boolean) | undefined;
    render: (record: D, api: RecordApi<P>) => ReactNode;
    actions?: ((record: D, api: RecordApi<P>) => ReactNode) | undefined;
    menu?: ((record: D, api: RecordApi<P>) => ReactNode) | undefined;
};

// The open record: its saves, its delete and restore, and what the reader is told about each.
function RecordPanel<D extends Revised, P extends object>(props: RecordProps<D, P>) {
    const t = useTranslations('common');
    const { record, guard, back } = props;
    const backLabel = useReturnLabel(back);
    const api = useRecord<D, P>(record, {
        listProp: props.listProp,
        url: props.url,
        close: props.close,
        readOnly: props.readOnly,
        toast: {
            message: props.deletedMessage,
            undo: t('undo'),
            failed: t('undoFailed'),
            dropped: t('editDropped'),
        },
    });

    useEffect(() => {
        guard.current = api.leave;

        return () => {
            guard.current = passthrough;
        };
    });

    const recordApi: RecordApi<P> = {
        save: api.save,
        errors: api.error?.fields ?? {},
        close: () => api.leave(props.close),
        settled: api.leave,
        revision: api.revision,
    };

    return (
        <EntityPanel
            name={props.name}
            saving={api.state}
            close={() => api.leave(props.close)}
            back={
                back && backLabel ? { label: backLabel, go: () => api.leave(() => router.visit(back.href)) } : undefined
            }
            pending={api.acting}
            remove={record.deleted_at || record.can_delete === false ? undefined : () => void api.remove()}
            actions={record.deleted_at ? undefined : props.actions?.(record, recordApi)}
            menu={record.deleted_at ? undefined : props.menu?.(record, recordApi)}
        >
            <div className="mb-4 grid gap-3 empty:hidden">
                {api.state === 'conflict' && (
                    <ErrorPanel action={{ label: t('reapply'), run: api.retry }}>{t('conflictReapply')}</ErrorPanel>
                )}
                {api.state === 'error' && (
                    <ErrorPanel action={{ label: t('retry'), run: api.retry }}>{t('errorState')}</ErrorPanel>
                )}
                {api.failed && <ErrorPanel>{t('error')}</ErrorPanel>}
                {record.deleted_at && <p className="text-sm text-text-muted">{t('inTrash')}</p>}
            </div>
            {props.render(record, recordApi)}
            {/* EP-B37: every record ends the same way; a module renders no delete of its own. */}
            <EntityFooter pending={api.acting} restore={record.deleted_at ? () => void api.restore() : undefined}>
                <EntityUpdated at={record.updated_at} />
                {record.activity && <EntityActivity entries={record.activity} createdAt={record.created_at} />}
            </EntityFooter>
            <EntityUnsavedDialog
                open={api.blocked !== null}
                cancel={() => api.resolveBlocked('cancel')}
                retry={() => api.resolveBlocked('retry')}
                discard={() => api.resolveBlocked('discard')}
            />
        </EntityPanel>
    );
}

const passthrough: Leave = (action) => action();
