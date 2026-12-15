import { Head, Link, usePage } from '@inertiajs/react';
import {
    CalendarDays,
    CircleCheck,
    NotebookPen,
    UserPlus,
    ClockAlert,
    ListChecks,
    Plus,
    Target,
    UsersRound,
} from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { useFormatter, useLocale, useTranslations } from 'use-intl';

import { buttonClass } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/cn';
import { atUtc } from '@/lib/days';
import { useCount } from '@/lib/format';
import type { SharedProps } from '@/types/shared';

import { Actions, Decisions, Stream, Week } from './home/Tiles';
import { links, type HomeSummary } from './home/types';

type Props = { today: string; home: HomeSummary };

const sections = [
    { key: 'today', icon: ListChecks, tone: 'text-text' },
    { key: 'overdue', icon: ClockAlert, tone: 'text-danger' },
    { key: 'waiting', icon: UsersRound, tone: 'text-text' },
    { key: 'kpis', icon: Target, tone: 'text-status-warn-ink' },
] as const;
const shortcuts = [
    { href: links.addTask, icon: Plus, label: 'addTask' },
    { href: '/notes?new=1', icon: NotebookPen, label: 'addNote' },
    { href: '/people?new=1', icon: UserPlus, label: 'addPerson' },
    { href: '/kpis?view=all', icon: Target, label: 'browseKpis' },
] as const;

type Focus = (typeof sections)[number]['key'];

export default function Home({ today, home: summary }: Props) {
    // After the workspace cutoff, the overdue query already includes everything due today.
    const home =
        summary.today.items[0]?.band === 'overdue' ? { ...summary, today: { count: 0, stale: 0, items: [] } } : summary;
    const t = useTranslations('home');
    const common = useTranslations('common');
    const format = useFormatter();
    const count = useCount();
    const locale = useLocale();
    const name = usePage<SharedProps>().props.user?.name.trim();
    const [selected, select] = useState<Focus | null>(null);
    const focus =
        selected ??
        (home.overdue.count || home.today.count
            ? null
            : home.kpis.count
              ? 'kpis'
              : home.waiting.count
                ? 'waiting'
                : null);
    const [greeting, setGreeting] = useState<'welcome' | 'morning' | 'afternoon' | 'evening'>('welcome');
    useEffect(() => {
        const hour = new Date().getHours();
        setGreeting(hour < 12 ? 'morning' : hour < 18 ? 'afternoon' : 'evening');
    }, [today]);
    const list = new Intl.ListFormat(locale, { type: 'conjunction' });
    const highlights = (['today', 'overdue', 'kpis'] as const)
        .filter((key) => home[key].count > 0)
        .map((key) => t(`headline_${key}`, { count: home[key].count }));
    if (!highlights.length) {
        if (home.waiting.count) highlights.push(t('headline_waiting', { count: home.waiting.count }));
        if (home.decisions.count) highlights.push(t('headline_decisions', { count: home.decisions.count }));
    }
    const quiet = sections.reduce((sum, { key }) => sum + home[key].count, home.decisions.count) <= 1;
    const date = format.dateTime(atUtc(today), {
        timeZone: 'UTC',
        weekday: 'long',
        day: 'numeric',
        month: 'long',
        year: 'numeric',
        calendar: 'gregory',
    });

    return (
        <>
            <Head title={common('brand')} />
            <div className="home-page mx-auto max-w-7xl px-4 py-4 sm:px-8 sm:py-6 xl:px-12">
                <header className="relative isolate grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 overflow-hidden rounded-3xl border bg-surface p-4 sm:px-7 sm:py-5">
                    <Dunes />
                    <p className="col-span-2 flex items-center gap-2 text-sm text-text-muted">
                        <CalendarDays className="size-4 text-accent" aria-hidden />
                        {date}
                    </p>
                    <h1 className="home-headline text-2xl leading-relaxed font-semibold wrap-anywhere sm:text-3xl sm:leading-relaxed">
                        {name ? t(greeting, { name }) : t('title')}
                    </h1>
                    <Link
                        href={links.addTask}
                        className={cn(buttonClass(), 'create-action h-11 px-3 sm:px-5 rtl:text-nav')}
                    >
                        <Plus aria-hidden />
                        <span>{t('addTask')}</span>
                    </Link>
                    <p className="col-span-2 text-base leading-relaxed text-text-muted rtl:text-[17px]">
                        {highlights.length ? t('summary', { items: list.format(highlights) }) : t('headline_clear')}
                    </p>
                </header>
                <div
                    role="group"
                    aria-label={t('overview')}
                    className="mt-4 grid grid-cols-2 gap-2 sm:mt-5 sm:grid-cols-4 sm:gap-4"
                >
                    {sections.map(({ key, icon: Icon, tone }) => {
                        const total = home[key].count;
                        return (
                            <button
                                key={key}
                                type="button"
                                aria-pressed={focus === key}
                                aria-controls="briefing"
                                aria-label={count(total) + ' ' + t(key)}
                                onClick={() => select(selected === key ? null : key)}
                                className="flex min-w-0 items-center justify-between gap-2 rounded-2xl border bg-surface px-3 py-2.5 sm:py-4 text-start transition-colors hover:border-accent/60 hover:bg-surface-raised aria-pressed:bg-accent-soft aria-pressed:ring-1 aria-pressed:ring-accent aria-pressed:ring-inset xl:px-5"
                            >
                                <span className="flex min-w-0 items-center gap-2 text-sm font-medium text-text-muted sm:rtl:text-base">
                                    <Icon
                                        className={cn('hidden size-5 shrink-0 xl:block', total > 0 && tone)}
                                        aria-hidden
                                    />
                                    {t(key)}
                                </span>
                                <span
                                    className={cn(
                                        'text-2xl font-semibold tabular-nums sm:text-3xl',
                                        total ? tone : 'text-text-muted',
                                    )}
                                >
                                    {count(total)}
                                </span>
                            </button>
                        );
                    })}
                </div>
                <div className="mt-4 grid gap-4 sm:mt-5 sm:gap-5 lg:grid-cols-[minmax(0,1.55fr)_minmax(19rem,1fr)] xl:gap-6">
                    <div id="briefing" className="flex min-w-0 flex-col [&>*]:grow" aria-live="polite">
                        {(focus ? home[focus].count : home.overdue.count + home.today.count) === 0 ? (
                            <section className="home-tile flex flex-col items-center justify-center gap-2 rounded-2xl border bg-surface px-5 py-8 text-center">
                                <CircleCheck aria-hidden className="mb-1 size-7 text-accent" strokeWidth={1.5} />
                                <h2 className="text-xl font-semibold first-letter:uppercase">
                                    {t(`quiet_${focus ?? 'actions'}`)}
                                </h2>
                                <p className="text-sm text-text-muted rtl:text-base">
                                    {t(`hint_${focus ?? 'actions'}`)}
                                </p>
                            </section>
                        ) : focus === 'waiting' || focus === 'kpis' ? (
                            <Stream section={focus} home={home} today={today} />
                        ) : (
                            <Actions home={home} today={today} filter={focus} />
                        )}
                    </div>
                    <div className="grid min-w-0 gap-4 sm:gap-5 xl:gap-6">
                        <Week home={home} today={today} />
                        {focus !== 'waiting' && home.waiting.count > 0 && (
                            <Stream compact section="waiting" home={home} today={today} />
                        )}
                    </div>
                    {focus !== 'kpis' && home.kpis.count > 0 && (
                        <div className="col-span-full min-w-0">
                            <Stream compact section="kpis" home={home} today={today} />
                        </div>
                    )}
                    {home.decisions.items.length > 0 && (
                        <div className="col-span-full min-w-0">
                            <Decisions decisions={home.decisions} />
                        </div>
                    )}
                    {quiet && (
                        <section className="home-tile col-span-full rounded-2xl border bg-surface p-4 sm:p-5">
                            <h2 className="text-xl font-semibold">{t('quickActions')}</h2>
                            <div className="mt-4 grid grid-cols-2 gap-3 md:grid-cols-4">
                                {shortcuts.map(({ href, icon: Icon, label }) => (
                                    <Link
                                        key={href}
                                        href={href}
                                        className="flex items-center justify-center gap-2 rounded-xl border px-2 py-3 text-center text-sm font-medium hover:border-accent/60 hover:bg-accent-soft rtl:text-base"
                                    >
                                        <Icon aria-hidden className="size-5 shrink-0 text-accent" />
                                        {t(label)}
                                    </Link>
                                ))}
                            </div>
                        </section>
                    )}
                </div>
            </div>
        </>
    );
}

Home.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

function Dunes() {
    return (
        <svg
            aria-hidden
            viewBox="0 0 760 200"
            preserveAspectRatio="none"
            className="pointer-events-none absolute inset-y-0 end-0 -z-10 h-full w-3/5 text-accent opacity-20 rtl:-scale-x-100"
        >
            {Array.from({ length: 16 }, (_, index) => (
                <path
                    key={index}
                    d={`M0 208 C240 210 310 ${20 + index * 7} 480 ${108 + index * 4} S650 ${176 - index * 6} 770 ${34 - index * 2}`}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="0.8"
                />
            ))}
        </svg>
    );
}
