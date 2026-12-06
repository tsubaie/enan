import type { Mentionable } from '@/components/markdown/mentions';
import { Link } from '@inertiajs/react';
import { CalendarRange, Flag, Gauge, Target, TrendingUp } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import type { AppliedFilters } from '@/entity/adapter/useListState';
import { AppShell } from '@/layouts/AppShell';
import type { Assignee } from '@/pages/tasks/types';

import { useKpiColumns } from './columns';
import { CreateKpi } from './CreateKpi';
import { KpiCard } from './KpiCard';
import { KpiDetail } from './KpiDetail';
import type { SharedProps } from '@/types/shared';

import { KpiMove } from './KpiMove';
import type { Kpi, KpiPatch, KpiRecord, ObjectiveOption } from './types';
import { useKpiFacets, useKpiGroup, useKpiMode, useKpiSorts, useKpiViews } from './views';

type Props = {
    kpis: { data: Kpi[]; per_page: number };
    /** How many KPIs each view holds under the current search, facets and compared period. */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: KpiRecord | null;
    /** KPIS-B06: the objectives a KPI can be filed under, in the order set for them. */
    objectives: ObjectiveOption[];
    categories: string[];
    /** The people a KPI can be given to. */
    assignees: Assignee[];
    /** EP-B54: everyone a comment can mention. */
    mentionable: Mentionable[];
    /** The reader may add, rename, order and delete objectives. */
    manages_objectives: boolean;
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
} & Pick<SharedProps, 'user'>;

export default function Index(props: Props) {
    const { kpis, filters, objectives, assignees, today } = props;
    const t = useTranslations('kpis');
    const views = useKpiViews();
    const sorts = useKpiSorts();
    const columns = useKpiColumns();
    const group = useKpiGroup();
    const mode = useKpiMode();
    const facets = useKpiFacets(objectives, props.categories, assignees);
    // KPIS-B27: a tile moves only in the scorecard's own order. The trash has no order to keep.
    const ordering = !filters.sort && filters.view !== 'trash';

    return (
        <EntityPage<Kpi, KpiRecord, KpiPatch>
            module="kpis"
            empty={{
                icon: Target,
                around: [TrendingUp, Gauge, Flag, CalendarRange],
                title: t('emptyTitle'),
                description: t('emptyDescription'),
                action: t('newKpi'),
            }}
            title={t('title')}
            listProp="kpis"
            items={kpis.data}
            detail={props.detail}
            views={views}
            counts={props.counts}
            filters={filters}
            sorts={sorts}
            facets={facets}
            mode={{
                ...mode,
                aside: props.manages_objectives && (
                    <Link
                        href="/admin/objectives"
                        className="text-sm text-text-muted underline-offset-4 hover:underline"
                    >
                        {t('objectives')}
                    </Link>
                ),
            }}
            searchLabel={t('searchList')}
            group={group}
            // KPIS-B07: needs attention first is an order inside each objective.
            groupedSorts={['attention']}
            tiles={true}
            storeUrl="/kpis"
            deletedMessage={t('deletedToast')}
            name={(kpi) => kpi.name}
            row={(kpi) => <KpiCard kpi={kpi} today={today} />}
            rowCorner={ordering ? (kpi) => <KpiMove kpi={kpi} items={kpis.data} /> : undefined}
            columns={columns}
            pageSize={kpis.per_page}
            readOnly={(kpi) => kpi.deleted_at !== null}
            record={(kpi, api) => (
                <KpiDetail
                    kpi={kpi}
                    today={today}
                    people={assignees}
                    objectives={objectives}
                    api={api}
                    me={props.user?.name}
                    mentionable={props.mentionable}
                />
            )}
            createForm={(api) => <CreateKpi api={api} people={assignees} objectives={objectives} />}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
