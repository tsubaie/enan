import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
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
            cell: (committee) => {
                const memberCount = committee.member_count ?? 0;
                const chair = committee.chair ?? null;

                if (chair) {
                    return (
                        <span className="inline-flex min-w-0 items-center gap-1.5">
                            <Avatar name={chair} size="xs" />
                            <bdi className="truncate">{chair}</bdi>
                            {memberCount > 1 && (
                                <span className="shrink-0 rounded-full bg-text/[0.06] px-1.5 py-px text-[0.6875rem] font-medium text-text-muted tabular-nums">
                                    +{count(memberCount - 1)}
                                </span>
                            )}
                        </span>
                    );
                }

                if (memberCount > 0) {
                    return (
                        <span className="text-text-muted tabular-nums">{t('memberCount', { count: memberCount })}</span>
                    );
                }

                return <bdi className="truncate">{committee.ownership}</bdi>;
            },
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
