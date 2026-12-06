import { CalendarDays, Landmark, ListTodo, NotebookPen, UsersRound } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import type { AppliedFilters } from '@/entity/adapter/useListState';
import { AppShell } from '@/layouts/AppShell';

import { useCommitteeColumns } from './columns';
import { CommitteeDetail } from './CommitteeDetail';
import { CommitteeRow } from './CommitteeRow';
import { CreateCommittee } from './CreateCommittee';
import type { Committee, CommitteePatch, CommitteeRecord } from './types';
import { useCommitteeFacets, useCommitteeGroup, useCommitteeSorts, useCommitteeViews } from './views';

type Props = {
    committees: { data: Committee[]; per_page: number };
    /** How many committees each view holds under the current search and scope (COMM-B02). */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: CommitteeRecord | null;
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
};

export default function Index({ committees, counts, filters, detail, today }: Props) {
    const t = useTranslations('committees');
    const views = useCommitteeViews();
    const sorts = useCommitteeSorts();
    const facets = useCommitteeFacets();
    const group = useCommitteeGroup();
    const columns = useCommitteeColumns();

    return (
        <EntityPage<Committee, CommitteeRecord, CommitteePatch>
            module="committees"
            empty={{
                icon: Landmark,
                around: [ListTodo, NotebookPen, UsersRound, CalendarDays],
                title: t('emptyTitle'),
                description: t('emptyDescription'),
                action: t('newCommittee'),
            }}
            title={t('title')}
            listProp="committees"
            items={committees.data}
            detail={detail}
            views={views}
            counts={counts}
            filters={filters}
            sorts={sorts}
            facets={facets}
            searchLabel={t('searchList')}
            group={group}
            storeUrl="/committees"
            deletedMessage={t('deletedToast')}
            name={(committee) => committee.name}
            row={(committee) => <CommitteeRow committee={committee} />}
            columns={columns}
            pageSize={committees.per_page}
            readOnly={(committee) => committee.deleted_at !== null}
            record={(committee, api) => <CommitteeDetail committee={committee} today={today} api={api} />}
            createForm={(api) => <CreateCommittee api={api} />}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
