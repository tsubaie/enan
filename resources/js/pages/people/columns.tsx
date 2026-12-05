import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import type { Column } from '@/entity/core/types';

import type { Person } from './types';

// Ported from Enan's PersonColumns (EP-B29). The initials stay beside the name: they are how a
// reader recognises a row they have seen before.
export function usePersonColumns(): Column<Person>[] {
    const t = useTranslations('people');
    const common = useTranslations('common');

    return [
        {
            key: 'name',
            head: t('fullName'),
            primary: true,
            cell: (person) => (
                <span className="flex min-w-0 items-center gap-3">
                    <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="sm" />
                    <bdi className="truncate font-medium">{person.full_name}</bdi>
                </span>
            ),
        },
        { key: 'organization', head: t('organization'), cell: (person) => <bdi>{person.organization}</bdi> },
        { key: 'role', head: t('roleTitle'), cell: (person) => <bdi>{person.role_title}</bdi> },
        { key: 'kind', head: t('kind'), cell: (person) => common(person.kind) },
        {
            key: 'tasks',
            head: t('openTasks'),
            numeric: true,
            cell: (person) => person.open_tasks > 0 && person.open_tasks,
        },
    ];
}
