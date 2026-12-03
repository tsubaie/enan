import { Head, InfiniteScroll, router } from '@inertiajs/react';
import { useEffect, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { ShowMore } from '@/components/ShowMore';
import { ShellTitle } from '@/layouts/AppShell';

import { EntityList } from '../core/EntityList';
import { EntityPanel } from '../core/EntityPanel';
import { EntityDetailSkeleton, EntityListSkeleton, EntityNotFound, EntityOutside } from '../core/EntityStates';
import { EntitySurface } from '../core/EntitySurface';
import { EntitySort, EntityToolbar, RailCreate, narrowed } from '../core/EntityToolbar';
import { EntityStats, EntityViews } from '../core/EntityViews';
import type { CreateApi, Entity, Group, SortOption, View } from '../core/types';
import { panelKey } from '../core/url-state';
import { useBreakpoint } from './useBreakpoint';
import { useListState, type AppliedFilters } from './useListState';
import { usePanelState } from './usePanelState';

type Props<T extends Entity, D extends Entity, C> = {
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
    /** Where a new record is posted. */
    storeUrl: string;
    name: (record: D) => string;
    row: (item: T) => ReactNode;
    record: (record: D) => ReactNode;
    createForm: (api: CreateApi<C>) => ReactNode;
};

// The one place a module's list + detail page meets Inertia. A module's page hands over its props
// and renderers and writes no address, breakpoint or visit code of its own (EP-A01).
export function EntityPage<T extends Entity, D extends Entity, C extends Record<string, unknown>>(
    props: Props<T, D, C>,
) {
    const t = useTranslations('common');
    const desktop = useBreakpoint();
    const panel = usePanelState('detail');
    const list = useListState(props.listProp, props.filters);
    const create = useCreate<C>(props.storeUrl, props.listProp, panel.close);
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
            <ShellTitle>{props.title}</ShellTitle>
            <EntitySurface
                panel={panelKey(state)}
                desktop={desktop}
                close={panel.close}
                rows={props.items.length}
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
                        />
                        {/* EP-B35: the strip stands in for the rail, so it shows only where the rail does not. */}
                        {!desktop && <EntityStats {...views} />}
                    </>
                }
                list={
                    <>
                        {detail && !list.pending && !props.items.some((item) => item.id === detail.id) && (
                            <EntityOutside showAll={list.showAll} />
                        )}
                        {list.pending ? (
                            <EntityListSkeleton />
                        ) : (
                            <InfiniteScroll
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
                                <EntityList
                                    items={props.items}
                                    current={state.panel}
                                    row={props.row}
                                    // EP-B14: an order the reader chose turns the headings off.
                                    group={list.state.sort ? undefined : props.group}
                                    partial={total !== undefined && props.items.length < total}
                                    narrowed={narrowed(list.state)}
                                    open={panel.open}
                                    create={panel.create}
                                    clear={list.clear}
                                />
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
                    <EntityPanel name={props.name(detail)} close={panel.close}>
                        {props.record(detail)}
                    </EntityPanel>
                ) : panel.loading ? (
                    <EntityDetailSkeleton />
                ) : (
                    <EntityNotFound close={panel.close} />
                )}
            </EntitySurface>
            {/* Below 1024 px the views and the sort are a sheet behind the Filter button (EP-B32). */}
            <Dialog open={filtersOpen && !desktop} onOpenChange={setFiltersOpen}>
                <DialogContent sheet={true} closeLabel={t('close')} className="max-h-[85dvh] overflow-y-auto">
                    <DialogTitle>{t('filter')}</DialogTitle>
                    <DialogDescription>{t('filterDescription')}</DialogDescription>
                    <EntityViews {...views} />
                    {props.sorts.length > 0 && (
                        <EntitySort state={list.state} sorts={props.sorts} change={list.change} />
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
}

// Posting a new record: the server redirects to the list with the new record open. The visit
// replaces the create form's history entry, so closing the record goes back to the list. That
// entry holds the rows from before the record existed, so it is told to fetch them again. Going
// back mounts the page afresh, which is why the flag lives outside the component.
let staleList = false;

function useCreate<C extends Record<string, unknown>>(
    storeUrl: string,
    listProp: string,
    cancel: () => void,
): CreateApi<C> {
    const [pending, setPending] = useState(false);
    const [errors, setErrors] = useState<Partial<Record<string, string>>>({});

    useEffect(
        () =>
            router.on('navigate', () => {
                if (staleList && !new URLSearchParams(window.location.search).has('panel')) {
                    staleList = false;
                    router.reload({ only: [listProp], reset: [listProp] });
                }
            }),
        [listProp],
    );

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
                    staleList = true;
                    setErrors({});
                },
            }),
    };
}
