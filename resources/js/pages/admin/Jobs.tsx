import { Head } from '@inertiajs/react';
import { ChevronDown, Clock, Cog } from 'lucide-react';
import { useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ShowMore } from '@/components/ShowMore';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { panel } from './types';
import { useWrite } from './write';

type State = 'failed' | 'completed';
type Job = {
    id: string;
    kind: string;
    state: State;
    at: string;
    queue?: string | null;
    attempts?: number | null;
    duration_ms?: number | null;
    actor?: string | null;
    error: string | null;
    meta?: Record<string, unknown> | null;
};
type Counts = { pending: number; delayed: number; running: number };
type Props = { jobs: Job[]; queue: Counts | null };

// ADMIN-B70: twenty-five, then Show more.
const PAGE = 25;

const stateTone: Record<State, string> = {
    failed: 'bg-danger-soft text-danger',
    completed: 'bg-success/12 text-success',
};

/** ADMIN-B43: a kind the catalog does not know is shown by its own name, in words. */
export function kindInWords(kind: string) {
    return kind.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[._:]+/g, ' ');
}

function formatDuration(ms: number, format: ReturnType<typeof useFormatter>): string {
    if (ms < 1000) {
        return format.number(ms, {
            style: 'unit',
            unit: 'millisecond',
            unitDisplay: 'short',
            maximumFractionDigits: 0,
        });
    }

    if (ms < 60_000) {
        return format.number(ms / 1000, {
            style: 'unit',
            unit: 'second',
            unitDisplay: 'short',
            maximumFractionDigits: 2,
        });
    }

    return format.number(ms / 60_000, {
        style: 'unit',
        unit: 'minute',
        unitDisplay: 'short',
        maximumFractionDigits: 1,
    });
}

// ADMIN-B15: how many jobs the queue holds, then what failed in the last seven days and what
// completed, each with its state as a chip in words; Retry for a failed one.
export default function Jobs({ jobs, queue }: Props) {
    const t = useTranslations('admin');
    const [shown, setShown] = useState(PAGE);

    return (
        <>
            <Head title={t('jobs')} />
            <div className="grid max-w-3xl gap-4">
                {queue && <QueueCounts counts={queue} />}
                {jobs.length === 0 ? (
                    <p className="entity-glass glass-static rounded-2xl border border-border/60 bg-bg/50 p-6 text-center text-sm font-light text-text-muted">
                        {t('noJobs')}
                    </p>
                ) : (
                    <ul className={panel}>
                        {jobs.slice(0, shown).map((job) => (
                            <JobRow key={`${job.state}:${job.id}`} job={job} />
                        ))}
                    </ul>
                )}
                {jobs.length > shown && (
                    <ShowMore shown={shown} total={jobs.length} pending={false} onMore={() => setShown(shown + PAGE)} />
                )}
            </div>
        </>
    );
}

Jobs.layout = adminLayout;

export function QueueCounts({ counts }: { counts: Counts }) {
    const t = useTranslations('admin');
    const figures = [
        [t('jobState_queued'), counts.pending],
        [t('jobState_delayed'), counts.delayed],
        [t('jobState_running'), counts.running],
    ] as const;

    return (
        <dl className={cn(panel, 'grid grid-cols-3 divide-x divide-y-0 divide-text/[0.06] rtl:divide-x-reverse')}>
            {figures.map(([label, count]) => (
                <div key={label} className="grid gap-0.5 px-4 py-3">
                    <dt className="text-xs text-text-muted">{label}</dt>
                    <dd className="font-display text-xl font-semibold text-text tabular-nums">{count}</dd>
                </div>
            ))}
        </dl>
    );
}

export function JobRow({ job }: { job: Job }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const format = useFormatter();
    const dateTime = useDateTime();
    const relative = useRelativeTime();
    const { send, pending } = useWrite();
    const [expanded, setExpanded] = useState(false);

    return (
        <li className="grid gap-2.5 px-4 py-3.5 transition-colors hover:bg-text/[0.02]">
            <div className="flex items-center gap-3">
                <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent/10 text-accent ring-1 ring-accent/15 ring-inset">
                    <Cog className="size-4" aria-hidden={true} />
                </span>
                <span className="grid min-w-0 flex-1 gap-0.5">
                    <span className="truncate text-sm font-medium text-text">
                        <bdi dir="ltr">{kindInWords(job.kind)}</bdi>
                    </span>
                    <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs font-light text-text-muted">
                        <time dateTime={job.at} title={dateTime(job.at)}>
                            {relative(job.at)}
                        </time>
                        {job.duration_ms != null && (
                            <>
                                <span aria-hidden={true}>·</span>
                                <span className="inline-flex items-center gap-1 tabular-nums">
                                    <Clock className="size-3 shrink-0 opacity-70" aria-hidden={true} />
                                    {formatDuration(job.duration_ms, format)}
                                </span>
                            </>
                        )}
                        {job.queue && (
                            <>
                                <span aria-hidden={true}>·</span>
                                <span className="font-mono text-[11px] opacity-80">
                                    <bdi dir="ltr">{job.queue}</bdi>
                                </span>
                            </>
                        )}
                        {job.attempts != null && job.attempts > 0 && (
                            <>
                                <span aria-hidden={true}>·</span>
                                <span className="tabular-nums">{t('jobAttempts', { count: job.attempts })}</span>
                            </>
                        )}
                        {job.actor && (
                            <>
                                <span aria-hidden={true}>·</span>
                                <span>{job.actor}</span>
                            </>
                        )}
                    </span>
                </span>
                {job.state === 'failed' && (
                    <Button
                        size="sm"
                        variant="outline"
                        className="h-7 shrink-0 rounded-full px-3 text-xs"
                        disabled={pending}
                        onClick={() => send({ url: `/admin/jobs/${job.id}/retry`, method: 'post' })}
                    >
                        {c('retry')}
                    </Button>
                )}
                <span
                    className={cn('shrink-0 rounded-full px-2.5 py-0.5 text-[11px] font-medium', stateTone[job.state])}
                >
                    {t(`jobState_${job.state}`)}
                </span>
                {job.meta && (
                    <Button
                        size="icon-sm"
                        variant="ghost"
                        className="size-7 shrink-0 text-text-muted hover:text-text"
                        aria-label={t('jobDetails')}
                        aria-expanded={expanded}
                        onClick={() => setExpanded((open) => !open)}
                    >
                        <ChevronDown
                            className={cn(
                                'size-3.5 transition-transform duration-200 motion-reduce:transition-none',
                                expanded && 'rotate-180',
                            )}
                            aria-hidden={true}
                        />
                    </Button>
                )}
            </div>
            {job.error && (
                <p className="rounded-xl bg-danger/10 px-3 py-2 text-start text-xs leading-relaxed text-danger">
                    <bdi dir="ltr">{job.error}</bdi>
                </p>
            )}
            {expanded && job.meta && (
                <pre
                    dir="ltr"
                    className="overflow-x-auto rounded-xl border border-border/50 bg-text/[0.03] px-3 py-2.5 text-left font-mono text-[11px] leading-relaxed text-text-muted"
                >
                    {JSON.stringify(job.meta, null, 2)}
                </pre>
            )}
        </li>
    );
}
