import { Head } from '@inertiajs/react';
import { Cog } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ShowMore } from '@/components/ShowMore';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { panel } from './types';
import { useWrite } from './write';

type State = 'queued' | 'running' | 'failed';
type Job = { id: string; kind: string; state: State; at: string; error: string | null };
type Props = { jobs: Job[] };

// ADMIN-B70: twenty-five, then Show more.
const PAGE = 25;

const stateTone: Record<State, string> = {
    queued: 'bg-surface-raised text-text-muted',
    running: 'bg-accent-soft text-accent',
    failed: 'bg-danger-soft text-danger',
};

/** ADMIN-B43: a kind the catalog does not know is shown by its own name, in words. */
export function kindInWords(kind: string) {
    return kind.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[._:]+/g, ' ');
}

// ADMIN-B15, ported from Enan's jobs list: what waits, what runs and what failed in the last seven
// days, each with its state as a chip in words; Cancel for a waiting job and Retry for a failed one.
export default function Jobs({ jobs }: Props) {
    const t = useTranslations('admin');
    const [shown, setShown] = useState(PAGE);

    return (
        <>
            <Head title={t('jobs')} />
            <div className="max-w-3xl">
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

export function JobRow({ job }: { job: Job }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const dateTime = useDateTime();
    const relative = useRelativeTime();
    const { send, pending } = useWrite();

    return (
        <li className="flex items-start gap-3 px-4 py-3.5 transition-colors hover:bg-text/[0.02]">
            <span className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent/10 text-accent ring-1 ring-accent/15 ring-inset">
                <Cog className="size-4" aria-hidden={true} />
            </span>
            <span className="grid min-w-0 flex-1 gap-0.5">
                <span className="text-sm font-medium text-text">
                    <bdi dir="ltr">{kindInWords(job.kind)}</bdi>
                </span>
                <time dateTime={job.at} title={dateTime(job.at)} className="text-xs font-light text-text-muted">
                    {relative(job.at)}
                </time>
                {job.error && (
                    <p className="mt-1 rounded-lg bg-danger/10 px-2.5 py-1.5 text-xs font-light text-danger" dir="ltr">
                        {job.error}
                    </p>
                )}
            </span>
            {job.state === 'queued' && (
                <Button
                    size="sm"
                    variant="outline"
                    className="h-7 self-center rounded-full px-3 text-xs"
                    disabled={pending}
                    onClick={() => send({ url: `/admin/jobs/${job.id}`, method: 'delete' })}
                >
                    {c('cancel')}
                </Button>
            )}
            {job.state === 'failed' && (
                <Button
                    size="sm"
                    variant="outline"
                    className="h-7 self-center rounded-full px-3 text-xs"
                    disabled={pending}
                    onClick={() => send({ url: `/admin/jobs/${job.id}/retry`, method: 'post' })}
                >
                    {c('retry')}
                </Button>
            )}
            <span
                className={cn(
                    'shrink-0 self-center rounded-full px-2.5 py-0.5 text-[11px] font-medium',
                    stateTone[job.state],
                )}
            >
                {t(`jobState_${job.state}`)}
            </span>
        </li>
    );
}
