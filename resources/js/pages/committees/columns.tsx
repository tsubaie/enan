import { useTranslations } from 'use-intl';

import type { Column } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { useCount, usePlainDate } from '@/lib/format';

import type { Committee } from './types';

// Ported from Enan's CommitteeColumns (EP-B29): the facts a card crowds into its trailing strip:
// how much work the committee holds, how much of that is late, and when it last met on paper.
export function useCommitteeColumns(): Column<Committee>[] {
    const t = useTranslations('committees');
    const date = usePlainDate();
    const count = useCount();

    return [
        {
            key: 'name',
            head: t('name'),
            primary: true,
            sort: 'name',
            cell: (committee) => <bdi className="line-clamp-2 font-medium">{committee.name}</bdi>,
        },
        { key: 'scope', head: t('scope'), cell: (committee) => t(committee.scope) },
        {
            key: 'ownership',
            head: t('ownership'),
            cell: (committee) => <bdi className="truncate">{committee.ownership}</bdi>,
        },
        {
            key: 'tasks',
            head: t('tasks'),
            numeric: true,
            sort: 'open_tasks',
            cell: ({ stats }) => `${count(stats.completed)}/${count(stats.open + stats.completed)}`,
        },
        {
            key: 'overdue',
            head: t('overdue'),
            numeric: true,
            cell: ({ stats }) =>
                stats.overdue > 0 && <span className="font-medium text-danger">{count(stats.overdue)}</span>,
        },
        {
            key: 'lastNote',
            head: t('lastNoteColumn'),
            numeric: true,
            cell: (committee) =>
                committee.last_note_date && (
                    <time dateTime={committee.last_note_date} className="whitespace-nowrap">
                        {date(committee.last_note_date)}
                    </time>
                ),
        },
        {
            key: 'status',
            head: t('status'),
            sort: 'status',
            cell: (committee) => (
                <span
                    className={cn(
                        'inline-flex items-center gap-2',
                        committee.status === 'archived' && 'text-text-muted',
                    )}
                >
                    <span
                        aria-hidden={true}
                        className={cn(
                            'size-2 rounded-full',
                            committee.status === 'active' ? 'bg-success' : 'bg-text-muted',
                        )}
                    />
                    {t(committee.status)}
                </span>
            ),
        },
    ];
}
