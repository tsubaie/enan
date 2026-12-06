import { useTranslations } from 'use-intl';

import type { Column } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { useKpiLabels } from './labels';
import type { Kpi } from './types';

// Ported from Enan's KpiColumns (EP-B29): the tile's arc answers "how far through is this one"; a
// column answers "how do these compare". Every figure the arc stood in for is here as a number.
export function useKpiColumns(): Column<Kpi>[] {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const value = (amount: number | null, kpi: Kpi) => (amount === null ? null : labels.value(amount, kpi.unit));

    return [
        {
            key: 'name',
            head: t('name'),
            primary: true,
            sort: 'name',
            cell: (kpi) => (
                <span dir="auto" className="line-clamp-2 font-medium">
                    {kpi.name}
                </span>
            ),
        },
        {
            key: 'status',
            head: t('statusColumn'),
            sort: 'status',
            cell: (kpi) => (
                <span className={cn('rounded-full px-2 py-0.5 text-xs font-medium', labels.chip(kpi.meta.status))}>
                    {labels.status(kpi.meta.status)}
                </span>
            ),
        },
        {
            key: 'current',
            head: t('currentReading'),
            numeric: true,
            cell: (kpi) => value(kpi.meta.value, kpi) ?? t('notAvailable'),
        },
        {
            key: 'target',
            head: t('effectiveTarget'),
            numeric: true,
            cell: (kpi) => value(kpi.meta.effective_target, kpi),
        },
        {
            key: 'achievement',
            head: t('achievement'),
            numeric: true,
            cell: (kpi) => kpi.meta.achievement !== null && labels.percent(kpi.meta.achievement),
        },
        {
            key: 'change',
            head: t('changeColumn'),
            numeric: true,
            sort: 'change',
            cell: (kpi) =>
                kpi.meta.percent_change !== null && (
                    <span className={labels.changeInk(kpi.meta.percent_change, kpi.direction)}>
                        {labels.change(kpi.meta.percent_change)}
                    </span>
                ),
        },
    ];
}
