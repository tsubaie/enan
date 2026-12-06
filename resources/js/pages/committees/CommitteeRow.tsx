import { NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import {
    CardBody,
    CardExcerpt,
    CardProgress,
    CardRow,
    CardTitle,
    CardTrail,
    CardWorkload,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';

import type { Committee } from './types';

// Ported from Enan's CommitteeRow (COMM-B02): uniform single-row card with name + ownership at the
// start and workload, progress, archived flag, and last note date at the trailing end.
export function CommitteeRow({ committee }: { committee: Committee }) {
    const t = useTranslations('committees');
    const date = usePlainDate();
    const { stats } = committee;
    const total = stats.open + stats.completed;

    return (
        <CardRow>
            <CardBody>
                <CardTitle>{committee.name}</CardTitle>
                {committee.ownership && <CardExcerpt>{committee.ownership}</CardExcerpt>}
            </CardBody>
            <CardTrail>
                <CardWorkload open={stats.open} late={stats.overdue} today={stats.today} showOpen={total === 0} />
                {committee.status === 'archived' && <Chip>{t('archived')}</Chip>}
                <CardProgress
                    done={stats.completed}
                    total={total}
                    label={t('taskProgress', { done: stats.completed, total })}
                />
                {committee.last_note_date && (
                    <span className={cn(cardFact, 'ps-1 tabular-nums max-lg:hidden')}>
                        <NotebookPen className={cardFactIcon} aria-hidden={true} />
                        <bdi>{t('lastNote', { date: date(committee.last_note_date) })}</bdi>
                    </span>
                )}
            </CardTrail>
        </CardRow>
    );
}
