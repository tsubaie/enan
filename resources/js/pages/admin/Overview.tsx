import { Head, Link } from '@inertiajs/react';
import { ChevronRight, CircleAlert, CircleCheck } from 'lucide-react';
import { useId, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { adminLayout } from '@/layouts/AdminLayout';
import { adminSections, type AdminPage } from '@/layouts/admin-sections';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { attentionOf, type Attention, type Summary } from './summary';
import { chipLink, panel } from './types';

// ADMIN-B39, ported from Enan's AdminOverview: it reads what the administration pages already load
// and says first whether anything needs the administrator, then lists the pages by group.
export default function Overview(summary: Summary) {
    const c = useTranslations('common');

    return (
        <>
            <Head title={c('admin')} />
            <div className="space-y-8">
                <AttentionList items={attentionOf(summary)} summary={summary} />
                {adminSections.map((section) => (
                    <SectionIndex key={section.group} section={section} summary={summary} />
                ))}
            </div>
        </>
    );
}

Overview.layout = adminLayout;

const attentionTarget: Record<Attention, { page: AdminPage; action: 'reviewJobs' | 'openBackups' | 'openAi' }> = {
    failedJobs: { page: 'jobs', action: 'reviewJobs' },
    noBackup: { page: 'backups', action: 'openBackups' },
    staleBackup: { page: 'backups', action: 'openBackups' },
    aiFailed: { page: 'ai', action: 'openAi' },
};

function AttentionList({ items, summary }: { items: Attention[]; summary: Summary }) {
    const t = useTranslations('admin');
    const titleId = useId();

    if (!items.length) {
        return (
            <p role="status" className="flex items-center gap-2 text-sm text-text-muted">
                <CircleCheck className="size-4 shrink-0 text-success" aria-hidden={true} />
                {t('attentionNone')}
            </p>
        );
    }

    return (
        <section aria-labelledby={titleId} className="grid gap-2">
            <h2 id={titleId} className="text-sm font-medium text-warning">
                {t('attentionTitle')}
            </h2>
            <ul className={panel}>
                {items.map((item) => (
                    <li key={item} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
                        <span className="flex min-w-0 flex-1 items-center gap-3">
                            <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-warning-soft">
                                <CircleAlert className="size-4 text-warning" aria-hidden={true} />
                            </span>
                            <span className="text-sm">
                                {item === 'failedJobs'
                                    ? t('attentionFailedJobs', { count: summary.failed_jobs })
                                    : item === 'noBackup'
                                      ? t('attentionNoBackup')
                                      : item === 'staleBackup'
                                        ? t('attentionStaleBackup')
                                        : t('attentionAiFailed')}
                            </span>
                        </span>
                        <Link href={`/admin/${attentionTarget[item].page}`} className={chipLink}>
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
            <h2 id={`admin-index-${section.group}`} className="mb-2 text-sm font-medium">
                {t(section.group)}
            </h2>
            <ul className={panel}>
                {section.pages.map(({ page, icon: Icon }) => (
                    <li key={page}>
                        <Link
                            href={`/admin/${page}`}
                            className="flex min-h-16 items-center gap-3.5 px-4 py-3 transition-colors hover:bg-[var(--nav-hover)]"
                        >
                            <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-surface-raised">
                                <Icon className="size-[18px] text-accent" strokeWidth={1.75} aria-hidden={true} />
                            </span>
                            <span className="min-w-0 flex-1">
                                <span className="block text-nav">{t(page)}</span>
                                <Line>
                                    <PageStatus page={page} summary={summary} />
                                </Line>
                            </span>
                            <ChevronRight
                                className="size-4 shrink-0 text-text-faint rtl:rotate-180"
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
        case 'ai':
            return t(
                summary.ai.source === 'none'
                    ? 'disabledAI'
                    : summary.ai.connection.state === 'ok'
                      ? 'connected'
                      : summary.ai.connection.state === 'failed'
                        ? 'aiConnectionFailed'
                        : 'aiNotTested',
            );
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
    return <span className="mt-0.5 block text-sm font-light text-text-muted">{children}</span>;
}
