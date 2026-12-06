import { AlertCircle, Archive, CalendarDays, CheckCircle2, Landmark, ListChecks, Trash2 } from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Facet, Group, SortOption, View } from '@/entity/core/types';

import { scopes, type Committee } from './types';

/** COMM-B02, grouped by Overview → Workload → Archive. */
export function useCommitteeViews(): View[] {
    const t = useTranslations('committees');
    const overview = t('sectionOverview');
    const workload = t('sectionWorkload');
    const archive = t('sectionArchive');

    return [
        { id: 'active', label: t('active'), icon: Landmark, section: overview },
        { id: 'all', label: t('all'), icon: Landmark, section: overview },
        { id: 'overdue', label: t('overdue'), icon: AlertCircle, section: workload, tone: 'danger' },
        { id: 'today', label: t('today'), icon: CalendarDays, section: workload },
        { id: 'open', label: t('open'), icon: ListChecks, section: workload },
        { id: 'completed', label: t('completed'), icon: CheckCircle2, section: workload },
        { id: 'archived', label: t('archived'), icon: Archive, section: archive },
        { id: 'trash', label: t('trash'), icon: Trash2, section: archive },
    ];
}

export function useCommitteeSorts(): SortOption[] {
    const t = useTranslations('committees');

    return [
        { id: '', label: t('default') },
        { id: 'name', label: t('name') },
        { id: 'status', label: t('status') },
        { id: 'open_tasks', label: t('open_tasks') },
        { id: 'manual', label: t('manual') },
    ];
}

export function useCommitteeFacets(): Facet[] {
    const t = useTranslations('committees');

    return [
        {
            key: 'scope',
            label: t('scope'),
            options: [{ value: '', label: t('all') }, ...scopes.map((scope) => ({ value: scope, label: t(scope) }))],
        },
    ];
}

/** COMM-B02: internal committees, then external ones; the trash is one flat list. */
export function useCommitteeGroup(): (committee: Committee) => Group | null {
    const t = useTranslations('committees');

    return (committee) => (committee.deleted_at ? null : { key: committee.scope, heading: t(committee.scope) });
}
