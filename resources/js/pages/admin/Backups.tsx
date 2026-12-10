import { Head, router, usePage, usePoll } from '@inertiajs/react';
import { CircleCheck, Download, LoaderCircle, ShieldCheck, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ShowMore } from '@/components/ShowMore';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { chipLink, panel } from './types';
import { useWrite } from './write';

type Backup = { id: string; created_at: string; bytes: number };
type Props = { backups: Backup[]; in_progress?: boolean };

// ADMIN-B70: the newest five, then Show more.
const PAGE = 5;

// ADMIN-B12, ported from Enan's AdminDataPage: the backups with Create, Download and Delete, and
// above the list the restore notice (ADMIN-B41), so it stays in one place however many there are.
export default function Backups({ backups, in_progress = false }: Props) {
    const t = useTranslations('admin');
    const flash = usePage().flash as { status?: unknown };
    const status = typeof flash.status === 'string' ? flash.status : null;
    const { send, pending } = useWrite();
    const { start: startPolling, stop: stopPolling } = usePoll(
        1200,
        { only: ['backups', 'in_progress'] },
        { autoStart: false },
    );
    const [shown, setShown] = useState(PAGE);
    const [phase, setPhase] = useState<'idle' | 'running' | 'done'>(() => (in_progress ? 'running' : 'idle'));
    const [progress, setProgress] = useState(() => (in_progress ? 25 : 0));
    const [baselineId, setBaselineId] = useState<string | null>(() => backups[0]?.id ?? null);
    const [highlightedId, setHighlightedId] = useState<string | null>(null);
    const latestId = backups[0]?.id ?? null;

    // Detect when a running backup finishes (either a newer backup appeared or the queue cleared).
    useEffect(() => {
        if (phase !== 'running') {
            return;
        }

        if (latestId && latestId !== baselineId) {
            setPhase('done');
            setProgress(100);
            setBaselineId(latestId);
            setHighlightedId(latestId);

            return;
        }

        if (!in_progress && !pending) {
            // Poll once more in case the job finished right as the page reloaded; stop if it failed/ended without a new backup.
            const check = window.setTimeout(() => {
                router.reload({
                    only: ['backups', 'in_progress'],
                    onSuccess: (page) => {
                        const next = page.props as unknown as Props;
                        const nextLatest = next.backups[0]?.id ?? null;

                        if (!next.in_progress && (!nextLatest || nextLatest === baselineId)) {
                            setPhase('idle');
                        }
                    },
                    onError: () => setPhase('idle'),
                    onHttpException: () => setPhase('idle'),
                    onNetworkError: () => setPhase('idle'),
                });
            }, 800);

            return () => window.clearTimeout(check);
        }
    }, [phase, in_progress, pending, latestId, baselineId]);

    // Smoothly advance the bar and poll the server while the backup job is running.
    useEffect(() => {
        if (phase !== 'running') {
            stopPolling();

            return;
        }

        startPolling();

        const tick = window.setInterval(() => {
            setProgress((current) => (current < 88 ? Math.min(88, current + Math.max(2, (90 - current) * 0.16)) : 88));
        }, 350);

        return () => {
            window.clearInterval(tick);
            stopPolling();
        };
    }, [phase, startPolling, stopPolling]);

    // Auto-dismiss the completed banner after a couple of seconds.
    useEffect(() => {
        if (phase !== 'done') {
            return;
        }

        const dismiss = window.setTimeout(() => setPhase('idle'), 3000);

        return () => window.clearTimeout(dismiss);
    }, [phase]);

    // Keep the newly created backup highlighted slightly longer than the completion banner, then fade back.
    useEffect(() => {
        if (!highlightedId) {
            return;
        }

        const clear = window.setTimeout(() => setHighlightedId(null), 6000);

        return () => window.clearTimeout(clear);
    }, [highlightedId]);

    const startBackup = () => {
        setBaselineId(latestId);
        setHighlightedId(null);
        setPhase('running');
        setProgress(18);
        send({ url: '/admin/backups', method: 'post', fail: () => setPhase('idle') });
    };

    return (
        <>
            <Head title={t('backups')} />
            <div className="max-w-3xl">
                <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
                    <p className="text-sm font-light text-text-muted">{t('backupDescription')}</p>
                    <Button
                        size="sm"
                        className="h-8 rounded-full px-3.5 text-xs"
                        disabled={pending || phase === 'running'}
                        onClick={startBackup}
                    >
                        {t('createBackup')}
                    </Button>
                </div>
                {status === 'backup-unavailable' && (
                    <p
                        role="status"
                        className="mb-4 rounded-2xl border border-border/60 bg-text/[0.03] px-4 py-3 text-xs text-text-muted"
                    >
                        {t('backupUnavailable')}
                    </p>
                )}
                {phase !== 'idle' && (
                    <div
                        role="status"
                        className={cn(
                            'mb-5 grid gap-2.5 rounded-2xl border p-4 transition-colors duration-300',
                            phase === 'done'
                                ? 'border-success/30 bg-success/[0.08]'
                                : 'border-accent/25 bg-accent/[0.06]',
                        )}
                    >
                        <div className="flex items-center justify-between gap-3 text-xs font-medium">
                            <span
                                className={cn(
                                    'flex items-center gap-2',
                                    phase === 'done' ? 'text-success' : 'text-accent',
                                )}
                            >
                                {phase === 'done' ? (
                                    <CircleCheck className="size-4 shrink-0" aria-hidden={true} />
                                ) : (
                                    <LoaderCircle
                                        className="size-4 shrink-0 animate-spin motion-reduce:animate-none"
                                        aria-hidden={true}
                                    />
                                )}
                                {phase === 'done' ? t('backupComplete') : t('backupInProgress')}
                            </span>
                            <span className={cn('tabular-nums', phase === 'done' ? 'text-success' : 'text-text-muted')}>
                                {Math.round(progress)}%
                            </span>
                        </div>
                        <div className="h-1.5 w-full overflow-hidden rounded-full bg-text/[0.08]">
                            <div
                                className={cn(
                                    'h-full rounded-full transition-[width,background-color] duration-300 ease-out',
                                    phase === 'done' ? 'bg-success' : 'bg-accent',
                                )}
                                style={{ width: `${progress}%` }}
                            />
                        </div>
                    </div>
                )}
                <div className="mb-6 grid gap-4 sm:grid-cols-2">
                    <section className="entity-glass glass-static rounded-2xl border border-border/60 bg-bg/50 p-5">
                        <h2 className="flex flex-wrap items-center gap-2 text-sm font-medium">
                            {t('restoreTitle')}
                            <span className="rounded-full bg-text/[0.07] px-2.5 py-0.5 text-[11px] font-normal text-text-muted">
                                {t('restoreSoon')}
                            </span>
                        </h2>
                        <p className="mt-1.5 text-xs leading-relaxed text-text-muted">{t('restoreComingSoon')}</p>
                    </section>
                    <section className="entity-glass glass-static rounded-2xl border border-border/60 bg-bg/50 p-5">
                        <h2 className="flex flex-wrap items-center gap-2 text-sm font-medium">
                            {t('scheduledBackupsTitle')}
                            <span className="rounded-full bg-text/[0.07] px-2.5 py-0.5 text-[11px] font-normal text-text-muted">
                                {t('restoreSoon')}
                            </span>
                        </h2>
                        <p className="mt-1.5 text-xs leading-relaxed text-text-muted">
                            {t('scheduledBackupsComingSoon')}
                        </p>
                    </section>
                </div>
                {backups.length === 0 ? (
                    <p className="entity-glass glass-static rounded-2xl border border-border/60 bg-bg/50 p-6 text-center text-sm font-light text-text-muted">
                        {t('noBackups')}
                    </p>
                ) : (
                    <ul className={panel}>
                        {backups.slice(0, shown).map((backup) => (
                            <BackupRow key={backup.id} backup={backup} highlighted={backup.id === highlightedId} />
                        ))}
                    </ul>
                )}
                {backups.length > shown && (
                    <ShowMore
                        shown={shown}
                        total={backups.length}
                        pending={false}
                        onMore={() => setShown(shown + PAGE)}
                    />
                )}
            </div>
        </>
    );
}

Backups.layout = adminLayout;

export function BackupRow({ backup, highlighted = false }: { backup: Backup; highlighted?: boolean }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const format = useFormatter();
    const dateTime = useDateTime();
    const relative = useRelativeTime();
    const { send, pending } = useWrite();
    const [open, setOpen] = useState(false);

    return (
        <li
            className={cn(
                'flex flex-col gap-3 px-4 py-3.5 transition-colors duration-300 sm:flex-row sm:items-center',
                highlighted ? 'bg-success/[0.10] ring-1 ring-success/25 ring-inset' : 'hover:bg-text/[0.02]',
            )}
        >
            <div className="flex min-w-0 flex-1 items-center gap-3">
                <span
                    className={cn(
                        'flex size-9 shrink-0 items-center justify-center rounded-xl ring-1 ring-inset transition-colors duration-300',
                        highlighted
                            ? 'bg-success/15 text-success ring-success/30'
                            : 'bg-accent/10 text-accent ring-accent/15',
                    )}
                >
                    <ShieldCheck className="size-4" aria-hidden={true} />
                </span>
                <span className="grid min-w-0 flex-1 gap-0.5">
                    <span className="text-sm leading-snug font-medium text-text">
                        {t('backupNamed', { date: dateTime(backup.created_at) })}
                    </span>
                    <time
                        dateTime={backup.created_at}
                        title={dateTime(backup.created_at)}
                        className="text-xs font-light text-text-muted"
                    >
                        {relative(backup.created_at)}
                    </time>
                </span>
            </div>
            <div className="flex items-center justify-end gap-2 sm:shrink-0">
                <a href={`/admin/backups/${backup.id}/download`} download className={chipLink}>
                    <Download className="size-3.5" aria-hidden={true} />
                    {t('backupDownload')}
                    {backup.bytes > 0 && (
                        <span className="text-text-muted tabular-nums">
                            {backup.bytes < 1_000_000
                                ? format.number(Math.max(1, Math.round(backup.bytes / 1000)), {
                                      style: 'unit',
                                      unit: 'kilobyte',
                                      unitDisplay: 'short',
                                      maximumFractionDigits: 0,
                                  })
                                : format.number(backup.bytes / 1_000_000, {
                                      style: 'unit',
                                      unit: 'megabyte',
                                      unitDisplay: 'short',
                                      maximumFractionDigits: 1,
                                  })}
                        </span>
                    )}
                </a>
                <Button
                    size="icon-sm"
                    variant="ghost"
                    className="text-text-muted hover:text-danger"
                    aria-label={t('backupDelete', { date: dateTime(backup.created_at) })}
                    onClick={() => setOpen(true)}
                >
                    <Trash2 className="size-4" aria-hidden={true} />
                </Button>
            </div>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent closeLabel={c('close')}>
                    <DialogTitle>{t('backupDeleteTitle')}</DialogTitle>
                    <DialogDescription>{t('backupDeleteConfirm')}</DialogDescription>
                    <DialogFooter>
                        <Button variant="outline" onClick={() => setOpen(false)}>
                            {t('backupKeep')}
                        </Button>
                        <Button
                            className="bg-danger text-white hover:bg-danger/90"
                            disabled={pending}
                            onClick={() =>
                                send({
                                    url: `/admin/backups/${backup.id}`,
                                    method: 'delete',
                                    done: () => setOpen(false),
                                })
                            }
                        >
                            {t('backupDeleteAction')}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </li>
    );
}
