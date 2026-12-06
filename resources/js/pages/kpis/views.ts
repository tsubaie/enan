import {
    CircleCheck,
    CircleDot,
    CircleHelp,
    CircleSlash,
    CircleX,
    Clock,
    Target,
    Trash2,
    TriangleAlert,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Facet, Group, SortOption, View } from '@/entity/core/types';
import type { Assignee } from '@/pages/tasks/types';

import { useKpiLabels } from './labels';
import type { Kpi, ObjectiveOption } from './types';

/** KPIS-B07, in the order the rail lists them. */
export function useKpiViews(): View[] {
    const t = useTranslations('kpis');

    return [
        { id: 'attention', label: t('attention'), icon: TriangleAlert },
        { id: 'all', label: t('all'), icon: Target },
        { id: 'on_target', label: t('on_target'), icon: CircleCheck },
        { id: 'near_target', label: t('near_target'), icon: CircleDot },
        { id: 'off_target', label: t('off_target'), icon: CircleX },
        { id: 'no_data', label: t('no_data'), icon: CircleHelp },
        { id: 'stale', label: t('stale'), icon: Clock },
        { id: 'no_target', label: t('no_target'), icon: CircleSlash },
        { id: 'trash', label: t('trash'), icon: Trash2, separated: true },
    ];
}

/** KPIS-B07: the scorecard narrows by objective, by category and by owner; `none` is the KPIs that name nobody. */
export function useKpiFacets(objectives: ObjectiveOption[], categories: string[], people: Assignee[]): Facet[] {
    const t = useTranslations('kpis');
    const any = { value: '', label: t('anyValue') };

    return [
        {
            key: 'objective',
            label: t('objective'),
            options: [
                any,
                { value: 'none', label: t('noObjective') },
                ...objectives.map((row) => ({ value: row.id, label: row.name })),
            ],
        },
        {
            key: 'category',
            label: t('category'),
            options: [any, ...categories.map((value) => ({ value, label: value }))],
        },
        {
            key: 'owner',
            label: t('owner'),
            options: [
                any,
                { value: 'none', label: t('noOwner') },
                ...people.map((row) => ({ value: row.id, label: row.name })),
            ],
        },
    ];
}

/** KPIS-B07, KPIS-B27: the workspace's own order first, then the ones the reader can choose. */
export function useKpiSorts(): SortOption[] {
    const t = useTranslations('kpis');

    return [
        { id: '', label: t('default') },
        { id: 'attention', label: t('attentionFirst') },
        { id: 'status', label: t('status') },
        { id: 'name', label: t('name') },
        { id: 'change', label: t('change') },
    ];
}

/** KPIS-B07: in the scorecard's own order the tiles sit under their objective. */
export function useKpiGroup(): (kpi: Kpi) => Group {
    const labels = useKpiLabels();

    return (kpi) => ({ key: kpi.objective_id ?? 'none', heading: labels.objective(kpi) });
}

/** KPIS-B26: the period the whole page is read against. */
export function useKpiMode() {
    const t = useTranslations('kpis');

    return {
        key: 'period',
        label: t('measuredAgainst'),
        options: [
            { value: 'previous', label: t('comparePrevious') },
            { value: '', label: t('compareCurrent') },
            { value: 'next', label: t('compareNext') },
        ],
    };
}
