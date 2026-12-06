import { Head, Link } from '@inertiajs/react';
import { ChevronRight, CircleAlert, CircleCheck } from 'lucide-react';
import { useId, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { adminLayout } from '@/layouts/AdminLayout';
import { adminSections, type AdminPage } from '@/layouts/admin-sections';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { attentionOf, type Attention, type Summary } from './summary';

// ADMIN-B39, ported from Enan's AdminOverview: it reads what the administration pages already load
// and says first whether anything needs the administrator, then lists the pages by group.
export default function Overview(summary: Summary) {
    const c = useTranslations('common');

    return (
        <>
            <Head title={c('admin')} />
            <div className="max-w-4xl space-y-8">
                <AttentionList items={attentionOf(summary)} summary={summary} />
                {adminSections.map((section) => (
                    <SectionIndex key={section.group} section={section} summary={summary} />
                ))}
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

function AttentionList({ items, summary }: { items: Attention[]; summary: Summary }) {
    const t = useTranslations('admin');
    const titleId = useId();

    if (!items.length) {
        return (
            <p
                role="status"
                className="flex items-center gap-2.5 rounded-2xl border border-success/20 bg-success/[0.06] px-4 py-3 text-sm text-text-muted"
            >
                <CircleCheck className="size-4 shrink-0 text-success" aria-hidden={true} />
                {t('attentionNone')}
            </p>
        );
    }

    return (
        <section aria-labelledby={titleId} className="grid gap-2.5">
            <h2 id={titleId} className="px-1 text-xs font-semibold text-warning">
                {t('attentionTitle')}
            </h2>
            <ul className="divide-y divide-warning/15 overflow-hidden rounded-2xl border border-warning/25 bg-warning/[0.07]">
                {items.map((item) => (
                    <li key={item} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
                        <span className="flex min-w-0 flex-1 items-center gap-3">
                            <span className="flex size-8 shrink-0 items-center justify-center rounded-xl bg-warning/15">
                                <CircleAlert className="size-4 text-warning" aria-hidden={true} />
                            </span>
                            <span className="text-sm font-medium text-text">
                                {item === 'failedJobs'
                                    ? t('attentionFailedJobs', { count: summary.failed_jobs })
                                    : item === 'noBackup'
                                      ? t('attentionNoBackup')
                                      : t('attentionStaleBackup')}
                            </span>
                        </span>
                        <Link
                            href={`/admin/${attentionTarget[item].page}`}
                            className="inline-flex h-8 shrink-0 items-center rounded-full bg-warning/15 px-3.5 text-xs font-medium text-warning ring-1 ring-warning/25 ring-inset transition-colors hover:bg-warning/25"
                        >
                            {t(attentionTarget[item].action)}
                        </Link>
                    </li>
                ))}
            </ul>
        </section>
    );
}

function SectionIndex({ section, summary }: { section: (typeof adminSections)[number]; summary: Summary }) {
    const t = useTranslations('admin');

    return (
        <section aria-labelledby={`admin-index-${section.group}`}>
            <h2 id={`admin-index-${section.group}`} className="mb-3 px-1 text-xs font-semibold text-text-muted">
                {t(section.group)}
            </h2>
            <ul className="grid gap-3 sm:grid-cols-2">
                {section.pages.map(({ page, icon: Icon }) => (
                    <li key={page} className="min-w-0">
                        <Link
                            href={`/admin/${page}`}
                            className="entity-card entity-glass group flex h-full items-center gap-3.5 rounded-2xl border border-border/60 bg-bg/55 p-4 transition-colors hover:border-accent/35"
                        >
                            <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-accent/10 ring-1 ring-accent/15 ring-inset">
                                <Icon className="size-[18px] text-accent" strokeWidth={1.75} aria-hidden={true} />
                            </span>
                            <span className="min-w-0 flex-1">
                                <span className="block truncate text-sm font-medium text-text">{t(page)}</span>
                                <Line>
                                    <PageStatus page={page} summary={summary} />
                                </Line>
                            </span>
                            <ChevronRight
                                className="size-4 shrink-0 text-text-muted/40 transition-transform group-hover:translate-x-0.5 group-hover:text-text-muted rtl:rotate-180 rtl:group-hover:-translate-x-0.5"
                                aria-hidden={true}
                            />
                        </Link>
                    </li>
                ))}
            </ul>
        </section>
    );
}

const described = {
    settings: 'overviewSettings',
    signin: 'overviewSignIn',
    mail: 'overviewMail',
    tasks: 'overviewTasks',
    notes: 'overviewNotes',
    objectives: 'overviewObjectives',
} as const;

function PageStatus({ page, summary }: { page: AdminPage; summary: Summary }) {
    const t = useTranslations('admin');

    switch (page) {
        case 'users':
            return t('overviewMembers', summary.members);
        case 'jobs':
            return summary.failed_jobs
                ? t('overviewJobsFailed', { count: summary.failed_jobs })
                : summary.active_jobs
                  ? t('overviewJobsActive', { count: summary.active_jobs })
                  : t('overviewJobsClear');
        case 'backups':
            return <Since at={summary.last_backup} label="overviewLastBackup" empty="noBackups" />;
        case 'audit':
            return <Since at={summary.last_change} label="overviewLastChange" empty="noAudit" />;
        default:
            return t(described[page]);
    }
}

// ADMIN-B39: the age of the last backup and of the last change is shown, not judged.
function Since({
    at,
    label,
    empty,
}: {
    at: string | null;
    label: 'overviewLastBackup' | 'overviewLastChange';
    empty: 'noBackups' | 'noAudit';
}) {
    const t = useTranslations('admin');
    const relative = useRelativeTime();
    const dateTime = useDateTime();

    if (!at) {
        return t(empty);
    }

    return t.rich(label, {
        ago: relative(at),
        time: (chunks) => (
            <time dateTime={at} title={dateTime(at)}>
                {chunks}
            </time>
        ),
    });
}

function Line({ children }: { children: ReactNode }) {
    return <span className="mt-0.5 block truncate text-xs font-normal text-text-muted">{children}</span>;
}
