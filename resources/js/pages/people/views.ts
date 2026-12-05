import { Building2, Globe, Trash2, UserCheck, UsersRound } from 'lucide-react';
import { useTranslations } from 'use-intl';

import type { Facet, View } from '@/entity/core/types';

/** PEOPLE-B02, in the order the rail lists them. */
export function usePersonViews(): View[] {
    const t = useTranslations('common');

    return [
        { id: 'all', label: t('all'), icon: UsersRound },
        { id: 'assignable', label: t('assignable'), icon: UserCheck },
        { id: 'internal', label: t('internal'), icon: Building2 },
        { id: 'external', label: t('external'), icon: Globe },
        { id: 'trash', label: t('trash'), icon: Trash2, separated: true },
    ];
}

/** PEOPLE-B02: the directory narrows by one tag and by one organization, out of the ones in use. */
export function usePersonFacets(tags: string[], organizations: string[]): Facet[] {
    const t = useTranslations('people');
    const common = useTranslations('common');
    const options = (values: string[]) => [
        { value: '', label: common('all') },
        ...values.map((value) => ({ value, label: value })),
    ];

    return [
        { key: 'tag', label: t('tags'), options: options(tags) },
        { key: 'organization', label: t('organization'), options: options(organizations) },
    ];
}
