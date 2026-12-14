import { Head, Link } from '@inertiajs/react';
import {
    ChevronRight,
    CircleAlert,
    CircleCheck,
    Cog,
    HardDrive,
    Landmark,
    ListTodo,
    Mail,
    NotebookPen,
    Target,
    Users,
    type LucideIcon,
} from 'lucide-react';
import { useId } from 'react';
import { useTranslations } from 'use-intl';

import { adminLayout } from '@/layouts/AdminLayout';
import type { AdminPage } from '@/layouts/admin-sections';
import { cn } from '@/lib/cn';
import { useCount, useDateTime, useRelativeTime } from '@/lib/format';

import { attentionOf, type Attention, type Summary } from './summary';

type DashboardProps = Summary & {
    stats: {
        open_tasks: number;
        overdue_tasks: number;
        live_notes: number;
        archived_notes: number;
        active_committees: number;
        total_committees: number;
        live_kpis: number;
        objectives: number;
        people: number;
    };
    backups_count: number;
    mail_ready: boolean;
};

// ADMIN-B39: Admin Mission Control — alerts, live workspace metrics, and system health.
export default function Overview(props: DashboardProps) {
    const c = useTranslations('common');
    const t = useTranslations('admin');
    const tasks = useTranslations('tasks');
    const kpis = useTranslations('kpis');
    const count = useCount();
    const { stats } = props;

    return (
        <>
            <Head title={c('admin')} />
            <div className="@container w-full space-y-7">
                <AttentionBanner items={attentionOf(props)} summary={props} />

                {/* Workspace pulse: 4 live metric tiles */}
                <section aria-label={t('overview')} className="grid grid-cols-2 gap-3 @3xl:grid-cols-4">
                    <StatTile
                        href="/tasks"
                        icon={ListTodo}
                        label={c('tasks')}
                        value={count(stats.open_tasks)}
                        badge={
                            stats.overdue_tasks > 0
                                ? { text: `${count(stats.overdue_tasks)} ${tasks('overdue')}`, tone: 'danger' }
                                : undefined
                        }
                    />
                    <StatTile
                        href="/notes"
                        icon={NotebookPen}
                        label={c('notes')}
                        value={count(stats.live_notes)}
                        sub={stats.archived_notes > 0 ? `${count(stats.archived_notes)} ${t('notes')}` : undefined}
                    />
                    <StatTile
                        href="/committees"
                        icon={Landmark}
                        label={c('committees')}
                        value={count(stats.active_committees)}
                        sub={`${count(stats.total_committees)} ${c('all')}`}
                    />
                    <StatTile
                        href="/kpis"
                        icon={Target}
                        label={c('kpis')}
                        value={count(stats.live_kpis)}
                        sub={`${count(stats.objectives)} ${kpis('objectives')}`}
                    />
                </section>

                {/* System health grid */}
                <SystemHealth props={props} />
            </div>
        </>
    );
}

Overview.layout = adminLayout;

const attentionTarget: Record<Attention, { page: AdminPage; action: 'reviewJobs' | 'openBackups' }> = {
    failedJobs: { page: 'jobs', action: 'reviewJobs' },
    noBackup: { page: 'backups', action: 'openBackups' },
    staleBackup: { page: 'backups', action: 'openBackups' },
};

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
                        <span className="flex min-w-0 flex-1 items-center gap-3">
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
                        <Link
                            href={`/admin/${attentionTarget[item].page}`}
                            className="inline-flex min-h-10 items-center rounded-[10px] border bg-surface px-4 text-nav font-medium text-text transition-colors hover:bg-surface-raised focus-visible:outline-2 focus-visible:outline-accent"
                        >
                            {t(attentionTarget[item].action)}
                        </Link>
                    </li>
                ))}
            </ul>
        </section>
    );
}

function StatTile({
    href,
    icon: Icon,
    label,
    value,
    sub,
    badge,
}: {
    href: string;
    icon: LucideIcon;
    label: string;
    value: string;
    sub?: string;
    badge?: { text: string; tone: 'danger' | 'accent' };
}) {
    return (
        <Link
            href={href}
            className="entity-card entity-surface group flex flex-col justify-between gap-3 rounded-2xl border border-border/60 bg-bg/55 p-3 sm:p-4 @3xl:p-5 transition-colors hover:border-accent/35"
        >
            <div className="flex items-center justify-between gap-1 sm:gap-2">
                <span className="text-sm sm:text-base font-medium text-text-muted">{label}</span>
                <span className="flex size-8 sm:size-10 shrink-0 items-center justify-center rounded-xl bg-accent/10 text-accent ring-1 ring-accent/15 ring-inset">
                    <Icon className="size-5" strokeWidth={1.75} aria-hidden={true} />
                </span>
            </div>
            <div className="flex flex-wrap items-baseline justify-between gap-2">
                <span className="font-display text-3xl font-semibold text-text tabular-nums">{value}</span>
                {badge ? (
                    <span
                        className={cn(
                            'inline-flex h-5 items-center rounded-full px-2 text-xs font-medium tabular-nums',
                            badge.tone === 'danger' ? 'bg-danger/12 text-danger' : 'bg-accent/12 text-accent',
                        )}
                    >
                        {badge.text}
                    </span>
                ) : (
                    sub && <span className="text-sm text-text-muted tabular-nums">{sub}</span>
                )}
            </div>
        </Link>
    );
}

function SystemHealth({ props }: { props: DashboardProps }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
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
            detail: `${t('overviewMembers', props.members)} · ${count(props.stats.people)} ${c('people')}`,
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
            tone: props.last_backup ? 'good' : 'warn',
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
                                    <span className="mt-0.5 block truncate text-sm text-text-muted">{row.detail}</span>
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
