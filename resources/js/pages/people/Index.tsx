import type { Mentionable } from '@/components/markdown/mentions';
import { Building2, Mail, Phone, Tag, UsersRound } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { EntityPage } from '@/entity/adapter/EntityPage';
import type { AppliedFilters } from '@/entity/adapter/useListState';
import { AppShell } from '@/layouts/AppShell';
import type { SharedProps } from '@/types/shared';

import { usePersonColumns } from './columns';
import { CreatePerson } from './CreatePerson';
import { PersonDetail } from './PersonDetail';
import { PersonRow } from './PersonRow';
import type { Person, PersonPatch, PersonRecord } from './types';
import { usePersonFacets, usePersonViews } from './views';

type Props = {
    people: { data: Person[]; per_page: number };
    /** How many people each view holds under the current search and facets. */
    counts: Record<string, number>;
    filters: AppliedFilters;
    /** The open record, when the address names one that exists (ADR 0086). */
    detail: PersonRecord | null;
    /** PEOPLE-B10: the tags in use on people not in the trash, most used first. */
    tags: { tag: string; count: number }[];
    organizations: string[];
    /** Today in the workspace's timezone, `YYYY-MM-DD`. */
    today: string;
    /** EP-B54: everyone a comment can mention (deferred after first paint). */
    mentionable?: Mentionable[] | undefined;
} & Pick<SharedProps, 'user'>;

export default function Index({
    people,
    counts,
    filters,
    detail,
    tags,
    organizations,
    today,
    user,
    mentionable,
}: Props) {
    const t = useTranslations();
    const names = tags.map((row) => row.tag);
    const views = usePersonViews();
    const columns = usePersonColumns();
    const facets = usePersonFacets(names, organizations);

    return (
        <EntityPage<Person, PersonRecord, PersonPatch>
            module="people"
            empty={{
                icon: UsersRound,
                around: [Building2, Mail, Phone, Tag],
                title: t('people.emptyTitle'),
                description: t('people.emptyDescription'),
                action: t('people.createLabel'),
            }}
            title={t('common.people')}
            listProp="people"
            items={people.data}
            detail={detail}
            views={views}
            counts={counts}
            filters={filters}
            // The directory has one order, by name, so it offers no choice of order.
            sorts={[]}
            facets={facets}
            searchLabel={t('people.searchList')}
            storeUrl="/people"
            deletedMessage={t('people.deletedToast')}
            name={(person) => person.full_name}
            row={(person) => <PersonRow person={person} />}
            columns={columns}
            pageSize={people.per_page}
            // What is already in the trash has nowhere further to go.
            bulkRemove={
                filters.view === 'trash'
                    ? undefined
                    : { url: '/people/deletions', message: t('people.deletedManyToast') }
            }
            readOnly={(person) => person.deleted_at !== null}
            record={(person, api) => (
                <PersonDetail
                    person={person}
                    today={today}
                    tags={names}
                    api={api}
                    me={user?.name}
                    mentionable={mentionable}
                />
            )}
            createForm={(api) => <CreatePerson api={api} />}
        />
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
