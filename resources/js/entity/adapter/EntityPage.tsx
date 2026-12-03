import type { InfiniteScrollRef } from '@inertiajs/core';
import { Head, InfiniteScroll, router, usePoll } from '@inertiajs/react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { ShowMore } from '@/components/ShowMore';
import { ShellTitle } from '@/layouts/AppShell';

import { EntityBulkBar } from '../core/EntityBulkBar';
import { EntityDeleteDialog, EntityUnsavedDialog } from '../core/EntityDialogs';
import { EntityFooter, EntityUpdated } from '../core/EntityFooter';
import { EntityList } from '../core/EntityList';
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
import { EntitySort, EntityToolbar, RailCreate, narrowed } from '../core/EntityToolbar';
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
import { panelKey } from '../core/url-state';
import { useSelection } from '../core/use-selection';
import { markListStale, useStaleList } from './stale-list';
import { useBreakpoint } from './useBreakpoint';
import { useBulkRemove } from './useBulkRemove';
import { useLayout } from './useLayout';
import { useListState, type AppliedFilters } from './useListState';
import { useNeighbours } from './useNeighbours';
import { usePanelState } from './usePanelState';
import { useRecord, type Leave } from './useRecord';

type Props<T extends Entity, D extends Revised, C, P> = {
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
    /** EP-B41: the search field's name, such as "Search tasks". */
    searchLabel: string;
    /** The heading a row is listed under while the list is in the module's own order (EP-B14). */
    group?: (item: T) => Group | null;
    /** Where a new record is posted; a record is saved and deleted at its id under it. */
    storeUrl: string;
    /** EP-B36a: what the Undo toast says. It names the kind of record, not its title. */
    deletedMessage: string;
    name: (record: D | T) => string;
    row: (item: T) => ReactNode;
    /** A row's own control, such as a completion toggle, outside the button that opens it (EP-B20). */
    rowAction?: (item: T) => ReactNode;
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
    createForm: (api: CreateApi<C>) => ReactNode;
};

// The one place a module's list + detail page meets Inertia. A module's page hands over its props
// and renderers and writes no address, breakpoint or visit code of its own (EP-A01).
export function EntityPage<T extends Entity, D extends Revised, C extends Record<string, unknown>, P extends object>(
    props: Props<T, D, C, P>,
) {
    const t = useTranslations('common');
    const desktop = useBreakpoint();
    const moves = usePanelState('detail');
    const facets = props.facets ?? [];
    const lists = useListState(
        props.listProp,
        props.filters,
        facets.map((facet) => facet.key),
    );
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
    const create = useCreate<C>(props.storeUrl, moves.close);

    useStaleList(props.listProp);
    useRefresh(props.listProp, props.items.length <= (props.pageSize ?? 0));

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
    const detail = props.detail && props.detail.id === state.panel ? props.detail : null;
    const total = props.counts[list.state.view];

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
                        <RailCreate create={panel.create} />
                        <EntityViews {...views} />
                    </>
                }
                toolbar={
                    <>
                        <EntityToolbar
                            state={list.state}
                            searchLabel={props.searchLabel}
                            sorts={props.sorts}
                            covered={panelKey(state) !== null}
                            change={list.change}
                            clear={list.clear}
                            create={panel.create}
                            openFilters={() => setFiltersOpen(true)}
                            facets={facets.length > 0}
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
                                        group={list.state.sort ? undefined : props.group}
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
                                        // EP-B14: an order the reader chose turns the headings off.
                                        group={list.state.sort ? undefined : props.group}
                                        partial={total !== undefined && props.items.length < total}
                                        narrowed={narrowed(list.state)}
                                        pending={list.pending}
                                        selection={selection}
                                        name={props.name}
                                        open={panel.open}
                                        create={panel.create}
                                        clear={list.clear}
                                    />
                                )}
                            </InfiniteScroll>
                        )}
                    </>
                }
            >
                {state.creating ? (
                    <EntityPanel name={props.title} close={panel.close}>
                        {props.createForm(create)}
                    </EntityPanel>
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
                        guard={guard}
                        render={props.record}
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
                <DialogContent sheet={!desktop} closeLabel={t('close')} className="max-h-[85dvh] overflow-y-auto">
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
    props: Pick<Props<T, Revised, unknown, unknown>, 'bulkRemove' | 'bulkActions' | 'listProp'>,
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
            // ADR 0085: the same confirm-and-reason dialog a single delete goes through.
            render: (items, finish) => (
                <EntityDeleteDialog
                    open={true}
                    pending={false}
                    title={t('deleteManyTitle')}
                    description={t('deleteManyDescription')}
                    cancel={() => finish(false)}
                    confirm={(reason) => {
                        void remove(
                            items.map((item) => item.id),
                            reason,
                        ).then(
                            () => finish(true),
                            () => finish(false, true),
                        );
                    }}
                />
            ),
        },
    ];
}

// EP-B18: the counts refresh every 60 seconds while the page is visible, and the rows with them
// while only the first page is loaded: asking for the list again starts it from its first page, which
// would take away rows the reader asked for with "Show more".
function useRefresh(listProp: string, firstPageOnly: boolean) {
    usePoll(60_000, () =>
        firstPageOnly ? { only: [listProp, 'counts', 'nav'], reset: [listProp] } : { only: ['counts', 'nav'] },
    );
}

// Posting a new record: the server redirects to the list with the new record open. The visit
// replaces the create form's history entry, so closing the record goes back to the list, whose
// rows are then fetched again.
function useCreate<C extends Record<string, unknown>>(storeUrl: string, cancel: () => void): CreateApi<C> {
    const [pending, setPending] = useState(false);
    const [errors, setErrors] = useState<Partial<Record<string, string>>>({});

    return {
        pending,
        errors,
        cancel,
        submit: (fields) =>
            router.post(storeUrl, fields as Record<string, never>, {
                replace: true,
                preserveScroll: true,
                onStart: () => setPending(true),
                onFinish: () => setPending(false),
                onError: setErrors,
                onSuccess: () => {
                    markListStale();
                    setErrors({});
                },
            }),
    };
}

type RecordProps<D extends Revised, P extends object> = {
    record: D;
    name: string;
    listProp: string;
    url: string;
    deletedMessage: string;
    close: () => void;
    /** Hands the page the way to leave this record without losing a save (EP-B11). */
    guard: { current: Leave };
    render: (record: D, api: RecordApi<P>) => ReactNode;
};

// The open record: its saves, its delete and restore, and what the reader is told about each.
function RecordPanel<D extends Revised, P extends object>(props: RecordProps<D, P>) {
    const t = useTranslations('common');
    const { record, guard } = props;
    const [deleting, setDeleting] = useState(false);
    const api = useRecord<D, P>(record, {
        listProp: props.listProp,
        url: props.url,
        close: props.close,
        toast: { message: props.deletedMessage, undo: t('undo'), failed: t('undoFailed') },
    });

    useEffect(() => {
        guard.current = api.leave;

        return () => {
            guard.current = passthrough;
        };
    });

    return (
        <EntityPanel name={props.name} saving={api.state} close={() => api.leave(props.close)}>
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
            {props.render(record, {
                save: api.save,
                errors: api.error?.fields ?? {},
                close: () => api.leave(props.close),
            })}
            {/* EP-B37: every record ends the same way; a module renders no delete of its own. */}
            <EntityFooter
                pending={api.acting}
                remove={record.deleted_at ? undefined : () => setDeleting(true)}
                restore={record.deleted_at ? () => void api.restore() : undefined}
            >
                <EntityUpdated at={record.updated_at} />
            </EntityFooter>
            <EntityDeleteDialog
                open={deleting}
                pending={api.acting}
                cancel={() => setDeleting(false)}
                confirm={(reason) => {
                    setDeleting(false);
                    void api.remove(reason);
                }}
            />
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
