import { Head, usePage } from '@inertiajs/react';
import { Download, ShieldCheck, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ShowMore } from '@/components/ShowMore';
import { adminLayout } from '@/layouts/AdminLayout';
import { useDateTime, useRelativeTime } from '@/lib/format';
import type { SharedProps } from '@/types/shared';

import { chipLink, panel } from './types';
import { useWrite } from './write';

type Backup = { id: string; created_at: string; bytes: number };
type Props = { backups: Backup[] };

// ADMIN-B70: the newest five, then Show more.
const PAGE = 5;

// ADMIN-B12, ported from Enan's AdminDataPage: the backups with Create, Download and Delete, and
// above the list the restore notice (ADMIN-B41), so it stays in one place however many there are.
export default function Backups({ backups }: Props) {
    const t = useTranslations('admin');
    const { status } = usePage<SharedProps>().props;
    const { send, pending } = useWrite();
    const [shown, setShown] = useState(PAGE);

    return (
        <>
            <Head title={t('backups')} />
            <div className="max-w-3xl">
                <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
                    <p className="text-sm font-light text-text-muted">{t('backupDescription')}</p>
                    <div className="flex flex-wrap items-center gap-2">
                        {/* ADMIN-B14: the whole workspace as one zip. */}
                        <a href="/admin/export" download className={`${chipLink} h-8 px-3.5`}>
                            <Download className="size-3.5" aria-hidden={true} />
                            {t('download')}
                        </a>
                        <Button
                            size="sm"
                            className="h-8 rounded-full px-3.5 text-xs"
                            disabled={pending}
                            onClick={() => send({ url: '/admin/backups', method: 'post' })}
                        >
                            {t('createBackup')}
                        </Button>
                    </div>
                </div>
                {status === 'backup-unavailable' && (
                    <p
                        role="status"
                        className="mb-4 rounded-2xl border border-border/60 bg-text/[0.03] px-4 py-3 text-xs text-text-muted"
                    >
                        {t('backupUnavailable')}
                    </p>
                )}
                {status === 'backup-started' && (
                    <p
                        role="status"
                        className="mb-4 rounded-2xl border border-accent/25 bg-accent/[0.06] px-4 py-3 text-xs text-accent"
                    >
                        {t('backupStarted')} {t('backupInProgress')}
                    </p>
                )}
                <section className="entity-glass glass-static mb-6 rounded-2xl border border-border/60 bg-bg/50 p-5">
                    <h2 className="flex flex-wrap items-center gap-2 text-sm font-medium">
                        {t('restoreTitle')}
                        <span className="rounded-full bg-text/[0.07] px-2.5 py-0.5 text-[11px] font-normal text-text-muted">
                            {t('restoreSoon')}
                        </span>
                    </h2>
                    <p className="mt-1.5 text-xs leading-relaxed text-text-muted">{t('restoreComingSoon')}</p>
                </section>
                {backups.length === 0 ? (
                    <p className="entity-glass glass-static rounded-2xl border border-border/60 bg-bg/50 p-6 text-center text-sm font-light text-text-muted">
                        {t('noBackups')}
                    </p>
                ) : (
                    <ul className={panel}>
                        {backups.slice(0, shown).map((backup) => (
                            <BackupRow key={backup.id} backup={backup} />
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

export function BackupRow({ backup }: { backup: Backup }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const format = useFormatter();
    const dateTime = useDateTime();
    const relative = useRelativeTime();
    const { send, pending } = useWrite();
    const [open, setOpen] = useState(false);

    return (
        <li className="flex items-center gap-3 px-4 py-3.5 transition-colors hover:bg-text/[0.02]">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent/10 text-accent ring-1 ring-accent/15 ring-inset">
                <ShieldCheck className="size-4" aria-hidden={true} />
            </span>
            <span className="grid min-w-0 flex-1 gap-0.5">
                <span className="text-sm font-medium text-text">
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
            <a href={`/admin/backups/${backup.id}/download`} download className={`${chipLink} self-center`}>
                <Download className="size-3.5" aria-hidden={true} />
                {t('backupDownload')}
                {backup.bytes > 0 && (
                    <span className="text-text-muted tabular-nums">
                        {format.number(backup.bytes / 1_000_000, {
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
                className="self-center text-text-muted hover:text-danger"
                aria-label={t('backupDelete', { date: dateTime(backup.created_at) })}
                onClick={() => setOpen(true)}
            >
                <Trash2 className="size-4" aria-hidden={true} />
            </Button>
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
