import { NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import {
    CardBody,
    CardExcerpt,
    CardFacts,
    CardProgress,
    CardTitle,
    CardWorkload,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';

import type { Committee } from './types';

// Ported from Enan's CommitteeRow (COMM-B02): the card answers what the list is opened for: who the
// committee belongs to, how much work is open, what is late or due today, and when it last met on
// paper. There is no status dot and no scope chip: the view says which committees are active and
// the group heading says internal or external. The trail fills the card's end: how much of the work
// is done (and "Archived") level with the name, the last note's date level with the facts.
export function CommitteeRow({ committee }: { committee: Committee }) {
    const t = useTranslations('committees');
    const date = usePlainDate();
    const { stats } = committee;
    const total = stats.open + stats.completed;

    return (
        <span className="flex min-w-0 flex-1 items-stretch gap-3">
            <CardBody>
                <CardTitle>{committee.name}</CardTitle>
                {committee.ownership && <CardExcerpt>{committee.ownership}</CardExcerpt>}
                <CardFacts>
                    <CardWorkload open={stats.open} late={stats.overdue} today={stats.today} />
                </CardFacts>
            </CardBody>
            <span className="flex shrink-0 flex-col items-end gap-2">
                <span className="flex items-center gap-2">
                    {committee.status === 'archived' && <Chip>{t('archived')}</Chip>}
                    <CardProgress
                        done={stats.completed}
                        total={total}
                        label={t('taskProgress', { done: stats.completed, total })}
                    />
                </span>
                {committee.last_note_date && (
                    <span className={cn(cardFact, 'mt-auto text-xs font-light text-text-muted tabular-nums')}>
                        <NotebookPen className={cardFactIcon} aria-hidden={true} />
                        <bdi>{t('lastNote', { date: date(committee.last_note_date) })}</bdi>
                    </span>
                )}
            </span>
        </span>
    );
}
