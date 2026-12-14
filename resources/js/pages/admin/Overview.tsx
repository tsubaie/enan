import { Head, Link } from '@inertiajs/react';
import { ChevronRight, CircleAlert, CircleCheck, Cog, HardDrive, Mail, Users, type LucideIcon } from 'lucide-react';
import { useId } from 'react';
import { useTranslations } from 'use-intl';

import { adminLayout } from '@/layouts/AdminLayout';
import { CreateBackup } from './CreateBackup';
import { cn } from '@/lib/cn';
import { useCount, useDateTime, useRelativeTime } from '@/lib/format';

import { attentionOf, type Attention, type Summary } from './summary';

type DashboardProps = Summary & {
    backups_count: number;
    mail_ready: boolean;
};

// ADMIN-B39: Surface maintenance alerts before the administrative controls.
export default function Overview(props: DashboardProps) {
    const c = useTranslations('common');
    const attention = attentionOf(props);

    return (
        <>
            <Head title={c('admin')} />
            <div className="@container w-full space-y-7">
                <AttentionBanner items={attention} summary={props} />
                <SystemHealth props={props} staleBackup={attention.includes('staleBackup')} />
            </div>
        </>
    );
}

Overview.layout = adminLayout;

function AttentionBanner({ items, summary }: { items: Attention[]; summary: Summary }) {
    const t = useTranslations('admin');
    const titleId = useId();

    if (!items.length) {
        return (
            <p
                role="status"
                className="flex items-center gap-2.5 rounded-2xl border border-success/20 bg-success/[0.06] px-4 py-3 text-sm text-text-muted"
            >
                <CircleCheck className="size-5 shrink-0 text-success" aria-hidden={true} />
                {t('attentionNone')}
            </p>
        );
    }

    return (
        <section aria-labelledby={titleId} className="grid gap-2">
            <h2 id={titleId} className="px-1 text-heading font-medium text-text">
                {t('attentionTitle')}
            </h2>
            <ul className="divide-y divide-warning/15 overflow-hidden rounded-2xl border border-warning/25 bg-warning/[0.07]">
                {items.map((item) => (
                    <li key={item} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
                        <span className="flex min-w-0 flex-auto items-center gap-3">
                            <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-warning/15">
                                <CircleAlert className="size-5 text-warning" aria-hidden={true} />
                            </span>
                            <span className="text-base font-medium text-text">
                                {item === 'failedJobs'
                                    ? t('attentionFailedJobs', { count: summary.failed_jobs })
                                    : item === 'noBackup'
                                      ? t('attentionNoBackup')
                                      : t('attentionStaleBackup')}
                            </span>
                        </span>
                        {item === 'failedJobs' ? (
                            <Link
                                href="/admin/jobs"
                                className="inline-flex min-h-10 items-center rounded-[10px] border bg-surface px-4 text-nav font-medium text-text transition-colors hover:bg-surface-raised focus-visible:outline-2 focus-visible:outline-accent"
                            >
                                {t('reviewJobs')}
                            </Link>
                        ) : (
                            <CreateBackup />
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}

function SystemHealth({ props, staleBackup }: { props: DashboardProps; staleBackup: boolean }) {
    const t = useTranslations('admin');
    const count = useCount();
    const relative = useRelativeTime();
    const dateTime = useDateTime();

    const rows: {
        href: string;
        icon: LucideIcon;
        title: string;
        detail: string;
        tone: 'good' | 'warn' | 'bad' | 'neutral';
    }[] = [
        {
            href: '/admin/users',
            icon: Users,
            title: t('users'),
            detail: t('overviewMembers', props.members),
            tone: 'good',
        },
        {
            href: '/admin/jobs',
            icon: Cog,
            title: t('jobs'),
            detail: props.failed_jobs
                ? t('overviewJobsFailed', { count: props.failed_jobs })
                : props.active_jobs
                  ? t('overviewJobsActive', { count: props.active_jobs })
                  : t('overviewJobsClear'),
            tone: props.failed_jobs ? 'bad' : props.active_jobs ? 'neutral' : 'good',
        },
        {
            href: '/admin/backups',
            icon: HardDrive,
            title: t('backups'),
            detail: props.last_backup
                ? `${count(props.backups_count)} · ${relative(props.last_backup)}`
                : t('noBackups'),
            tone: props.last_backup && !staleBackup ? 'good' : 'warn',
        },
        {
            href: '/admin/mail',
            icon: Mail,
            title: t('mail'),
            detail: props.mail_ready ? t('mailSaved') : t('mailNotSetUp'),
            tone: props.mail_ready ? 'good' : 'neutral',
        },
    ];

    return (
        <section aria-label={t('groupMaintenance')} className="grid gap-2.5">
            <h2 className="px-1 text-heading font-medium text-text">{t('groupMaintenance')}</h2>
            <ul className="grid gap-3 sm:grid-cols-2">
                {rows.map((row) => {
                    const Icon = row.icon;

                    return (
                        <li key={row.href} className="min-w-0">
                            <Link
                                href={row.href}
                                title={
                                    row.href === '/admin/backups' && props.last_backup
                                        ? dateTime(props.last_backup)
                                        : undefined
                                }
                                className="entity-card entity-surface group flex h-full items-center gap-4 rounded-2xl border border-border/60 bg-bg/55 p-3 sm:p-4 @3xl:p-5 transition-colors hover:border-accent/35"
                            >
                                <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-text/[0.05] text-text-muted">
                                    <Icon className="size-5" strokeWidth={1.75} aria-hidden={true} />
                                </span>
                                <span className="min-w-0 flex-1">
                                    <span className="flex items-center gap-2 text-base font-medium text-text">
                                        {row.title}
                                        <span
                                            aria-hidden={true}
                                            className={cn(
                                                'size-1.5 rounded-full',
                                                row.tone === 'good' && 'bg-success',
                                                row.tone === 'warn' && 'bg-warning',
                                                row.tone === 'bad' && 'bg-danger',
                                                row.tone === 'neutral' && 'bg-text-muted/40',
                                            )}
                                        />
                                    </span>
                                    <span className="mt-0.5 block text-sm text-text-muted">{row.detail}</span>
                                </span>
                                <ChevronRight
                                    className="size-5 shrink-0 text-text-faint transition-transform motion-safe:group-hover:translate-x-0.5 group-hover:text-text-muted rtl:rotate-180 motion-safe:rtl:group-hover:-translate-x-0.5"
                                    aria-hidden={true}
                                />
                            </Link>
                        </li>
                    );
                })}
            </ul>
        </section>
    );
}
