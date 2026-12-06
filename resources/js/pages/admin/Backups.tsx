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
            <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
                <p className="text-sm text-text-muted">{t('backupDescription')}</p>
                <div className="flex flex-wrap gap-2">
                    {/* ADMIN-B14: the whole workspace as one zip. */}
                    <a href="/admin/export" download className={`${chipLink} h-9 text-sm`}>
                        <Download className="size-4" aria-hidden={true} />
                        {t('download')}
                    </a>
                    <Button disabled={pending} onClick={() => send({ url: '/admin/backups', method: 'post' })}>
                        {t('createBackup')}
                    </Button>
                </div>
            </div>
            {status === 'backup-unavailable' && (
                <p role="status" className="mb-4 text-sm text-text-muted">
                    {t('backupUnavailable')}
                </p>
            )}
            {status === 'backup-started' && (
                <p role="status" className="mb-4 text-sm text-text-muted">
                    {t('backupStarted')} {t('backupInProgress')}
                </p>
            )}
            <section className="mb-6 rounded-xl border bg-bg/50 p-5">
                <h2 className="flex flex-wrap items-center gap-2 text-sm font-medium">
                    {t('restoreTitle')}
                    <span className="rounded-full bg-surface-raised px-2 py-0.5 text-[11px] font-normal text-text-muted">
                        {t('restoreSoon')}
                    </span>
                </h2>
                <p className="mt-2 text-sm font-light text-text-muted">{t('restoreComingSoon')}</p>
            </section>
            {backups.length === 0 ? (
                <p className="text-sm text-text-muted">{t('noBackups')}</p>
            ) : (
                <ul className={panel}>
                    {backups.slice(0, shown).map((backup) => (
                        <BackupRow key={backup.id} backup={backup} />
                    ))}
                </ul>
            )}
            {backups.length > shown && (
                <ShowMore shown={shown} total={backups.length} pending={false} onMore={() => setShown(shown + PAGE)} />
            )}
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
        <li className="flex items-start gap-3 px-4 py-3">
            <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-full bg-surface-raised text-accent">
                <ShieldCheck className="size-4" aria-hidden={true} />
            </span>
            <span className="grid min-w-0 flex-1 gap-1">
                <span className="text-sm">{t('backupNamed', { date: dateTime(backup.created_at) })}</span>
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
                variant="secondary"
                className="self-center"
                aria-label={t('backupDelete', { date: dateTime(backup.created_at) })}
                onClick={() => setOpen(true)}
            >
                <Trash2 aria-hidden={true} />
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
