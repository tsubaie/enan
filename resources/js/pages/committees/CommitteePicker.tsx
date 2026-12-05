import { Link } from '@inertiajs/react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';

import type { CommitteeChoice } from './types';

/** COMM-I03: a committee that is archived or in the trash says so wherever its work names it. */
export function useCommitteeLabel(): (committee: CommitteeChoice) => string {
    const t = useTranslations('committees');

    return (committee) =>
        committee.deleted || committee.status === 'archived'
            ? `${committee.name} (${t(committee.deleted ? 'trash' : 'archived')})`
            : committee.name;
}

/** COMM-B03: a committee that is archived or in the trash takes no new work. */
export const takesWork = (committee: CommitteeChoice) => committee.status === 'active' && !committee.deleted;

type Props = {
    value: string;
    onChange: (id: string) => void;
    /** The page's committees; only the ones that take new work are offered. */
    committees: CommitteeChoice[];
    /** The committee the record names now, kept in the list when it can no longer be chosen. */
    current?: CommitteeChoice | null | undefined;
    name?: string | undefined;
};

// Ported from Enan's CommitteePicker: no committee, then the active ones by name.
export function CommitteeSelect({ value, onChange, committees, current = null, name }: Props) {
    const t = useTranslations('committees');
    const label = useCommitteeLabel();
    const offered = committees.filter(takesWork);
    const held = current && !offered.some((committee) => committee.id === current.id);
    const items = [
        // Every label truncates: the property strip gives the picker a narrow column.
        { value: '', text: t('none'), label: <span className="truncate">{t('none')}</span> },
        ...[...(held ? [current] : []), ...offered].map((committee) => ({
            value: committee.id,
            text: label(committee),
            label: <bdi className="truncate">{label(committee)}</bdi>,
        })),
    ];

    return <ChoiceSelect items={items} value={value} label={t('committee')} name={name} onChange={onChange} />;
}

// Ported from Enan's CommitteeChip: the committee's name, which opens it.
export function CommitteeChip({ committee }: { committee: CommitteeChoice }) {
    const label = useCommitteeLabel()(committee);

    return (
        <Link
            href={`/committees?view=${committee.deleted ? 'trash' : 'all'}&panel=${committee.id}`}
            title={label}
            // Above the table row's own open button, which covers the row.
            className="relative z-10 inline-block max-w-40 truncate text-xs text-accent hover:underline"
        >
            <bdi>{label}</bdi>
        </Link>
    );
}

/** The committee facet Tasks and Notes share. */
export function useCommitteeFacet(committees: CommitteeChoice[]) {
    const t = useTranslations('committees');
    const label = useCommitteeLabel();

    return {
        key: 'committee',
        label: t('committee'),
        options: [
            { value: '', label: t('all') },
            ...committees.map((committee) => ({ value: committee.id, label: label(committee) })),
        ],
    };
}
