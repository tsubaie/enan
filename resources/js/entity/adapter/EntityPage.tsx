import { Head, InfiniteScroll, router } from '@inertiajs/react';
import { CirclePlus } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ShellTitle } from '@/layouts/AppShell';

import { EntityList } from '../core/EntityList';
import { EntityPanel } from '../core/EntityPanel';
import { EntityDetailSkeleton, EntityNotFound, EntityOutside } from '../core/EntityStates';
import { EntitySurface } from '../core/EntitySurface';
import type { CreateApi, Entity } from '../core/types';
import { panelKey } from '../core/url-state';
import { useBreakpoint } from './useBreakpoint';
import { usePanelState } from './usePanelState';

type Props<T extends Entity, D extends Entity, C> = {
    title: string;
    /** The name of the page prop that holds the list, which "Show more" reloads. */
    listProp: string;
    items: T[];
    detail: D | null;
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
    const create = useCreate<C>(props.storeUrl, props.listProp, panel.close);
    const { state } = panel;
    const detail = props.detail && props.detail.id === state.panel ? props.detail : null;

    return (
        <>
            <Head title={props.title} />
            <ShellTitle>{props.title}</ShellTitle>
            <EntitySurface
                panel={panelKey(state)}
                desktop={desktop}
                close={panel.close}
                rows={props.items.length}
                toolbar={
                    <div className="entity-toolbar flex items-center gap-2 px-4 py-3 min-[32rem]:ps-0 lg:pe-6">
                        <Button className="ms-auto" onClick={panel.create}>
                            <CirclePlus aria-hidden={true} />
                            {t('create')}
                        </Button>
                    </div>
                }
                list={
                    <>
                        {detail && !props.items.some((item) => item.id === detail.id) && <EntityOutside />}
                        <InfiniteScroll
                            data={props.listProp}
                            manual={true}
                            preserveUrl={true}
                            next={({ loading, fetch, hasMore }) =>
                                hasMore && (
                                    <div className="px-4 pt-2 pb-6 min-[32rem]:ps-0">
                                        <Button variant="outline" onClick={fetch} disabled={loading}>
                                            {t(loading ? 'loading' : 'more')}
                                        </Button>
                                    </div>
                                )
                            }
                        >
                            <EntityList
                                items={props.items}
                                current={state.panel}
                                row={props.row}
                                open={panel.open}
                                create={panel.create}
                            />
                        </InfiniteScroll>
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
