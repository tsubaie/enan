import { NotebookPen, UsersRound } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import {
    CardBody,
    CardExcerpt,
    CardProgress,
    CardRow,
    CardTitle,
    CardTrail,
    CardTrailLine,
    CardWorkload,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';
import { useNoteDate } from '@/pages/notes/date-label';

import type { Committee } from './types';

// Ported from Enan's CommitteeRow (COMM-B02): uniform single-row card with name + ownership/roster at the
// start and workload, progress, archived flag, and last note date at the trailing end.
export function CommitteeRow({ committee, today }: { committee: Committee; today: string }) {
    const t = useTranslations('committees');
    const date = useNoteDate(today);
    const count = useCount();
    const { stats } = committee;
    const total = stats.open + stats.completed;
    // The last note sits on its own line, under the committee's work.
    const hasContext = Boolean(committee.last_note_date);
    const memberCount = committee.member_count ?? 0;
    const chair = committee.chair ?? null;

    return (
        <CardRow>
            <CardBody>
                <CardTitle>{committee.name}</CardTitle>
                {chair ? (
                    <span className="mt-0.5 flex min-w-0 items-center gap-1.5 text-xs text-text-muted">
                        <Avatar name={chair} size="xs" />
                        <bdi className="truncate">{chair}</bdi>
                        {memberCount > 1 && (
                            <span className="shrink-0 rounded-full bg-text/[0.06] px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                                +{count(memberCount - 1)}
                            </span>
                        )}
                    </span>
                ) : memberCount > 0 ? (
                    <span className="mt-0.5 flex min-w-0 items-center gap-1 text-xs text-text-muted tabular-nums">
                        <UsersRound className="size-3 shrink-0" aria-hidden={true} />
                        {t('memberCount', { count: memberCount })}
                    </span>
                ) : (
                    committee.ownership && <CardExcerpt>{committee.ownership}</CardExcerpt>
                )}
            </CardBody>
            <CardTrail stacked={hasContext}>
                <CardTrailLine>
                    <CardWorkload open={stats.open} late={stats.overdue} today={stats.today} showOpen={total === 0} />
                    {committee.status === 'archived' && <Chip>{t('archived')}</Chip>}
                    <CardProgress
                        done={stats.completed}
                        total={total}
                        label={t('taskProgress', { done: stats.completed, total })}
                    />
                </CardTrailLine>
                {hasContext && (
                    <CardTrailLine>
                        {committee.last_note_date && (
                            <span className={cn(cardFact, 'ps-1 tabular-nums max-lg:hidden')}>
                                <NotebookPen className={cardFactIcon} aria-hidden={true} />
                                <bdi>{t('lastNote', { date: date(committee.last_note_date) })}</bdi>
                            </span>
                        )}
                    </CardTrailLine>
                )}
            </CardTrail>
        </CardRow>
    );
}
