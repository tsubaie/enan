import { Head, Link, usePage } from '@inertiajs/react';
import {
    ArrowRight,
    ArrowUpRight,
    CalendarCheck,
    CalendarDays,
    CircleCheck,
    NotebookPen,
    UserPlus,
    ClockAlert,
    ListChecks,
    Mic,
    Plus,
    Target,
    UsersRound,
} from 'lucide-react';
import { Fragment, useEffect, useState, type ReactNode } from 'react';
import { useFormatter, useLocale, useTranslations } from 'use-intl';

import { buttonClass } from '@/components/Button';
import { Sparkline } from '@/components/Sparkline';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/cn';
import { atUtc } from '@/lib/days';
import { useCount } from '@/lib/format';
import type { SharedProps } from '@/types/shared';

import { Actions, Decisions, Stream, Week } from './home/Tiles';
import { links, type HomeSummary } from './home/types';

type Props = { today: string; home: HomeSummary };

const sections = [
    { key: 'today', icon: ListChecks, tone: '[--tone:var(--tone-today)]' },
    { key: 'overdue', icon: ClockAlert, tone: '[--tone:var(--danger)]' },
    { key: 'waiting', icon: UsersRound, tone: '[--tone:var(--tone-waiting)]' },
    { key: 'kpis', icon: Target, tone: '[--tone:var(--tone-kpis)]' },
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
    const shared = usePage<SharedProps>().props;
    const name = shared.user?.name.trim();
    const voicePending = shared.ai_enabled ? (shared.nav?.voice ?? 0) : 0;
    const [selected, select] = useState<Focus | null>(null);
    const [filtered, setFiltered] = useState(false);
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
    const supporting = (['waiting', 'kpis'] as const).filter((key) => focus !== key && home[key].count > 0);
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
            <div className="home-page mx-auto max-w-[92rem] px-4 pt-5 pb-10 sm:px-6 sm:pt-7 xl:px-10">
                <header className="flex flex-col gap-4 px-0.5 sm:flex-row sm:items-center sm:justify-between sm:gap-8">
                    <div className="min-w-0">
                        <p className="flex items-center gap-2.5 text-sm text-text-muted ltr:text-[11px] ltr:font-medium ltr:tracking-[0.14em] ltr:uppercase">
                            <CalendarDays className="size-4 text-accent" strokeWidth={1.7} aria-hidden />
                            {date}
                        </p>
                        <h1 className="home-headline mt-2.5 mb-1.5 text-[clamp(1.75rem,3vw,3rem)] leading-tight font-[300] wrap-anywhere ltr:tracking-[-0.035em] rtl:leading-snug">
                            {name ? t(greeting, { name }) : t('title')}
                        </h1>
                        <p className="text-sm leading-relaxed text-text-muted sm:text-base rtl:text-[17px]">
                            {highlights.length ? t('summary', { items: list.format(highlights) }) : t('headline_clear')}
                        </p>
                        {voicePending > 0 && (
                            <Link
                                href="/voice"
                                aria-label={`${t('voicePending', { count: voicePending })} · ${t('openVoiceInbox')}`}
                                className={cn(
                                    buttonClass(),
                                    'group mt-4 h-auto min-h-10 max-w-full py-1.5 whitespace-normal pointer-coarse:min-h-11',
                                )}
                            >
                                <Mic strokeWidth={1.7} aria-hidden />
                                <span className="min-w-0">{t('voicePending', { count: voicePending })}</span>
                                <ArrowRight
                                    className="opacity-70 transition-opacity group-hover:opacity-100 rtl:rotate-180"
                                    aria-hidden
                                />
                            </Link>
                        )}
                    </div>
                    <Progress
                        done={summary.done_today}
                        total={summary.done_today + summary.today.count}
                        overdue={summary.overdue.count}
                        today={today}
                    />
                </header>
                <div
                    role="group"
                    aria-label={t('overview')}
                    className="mt-5 grid grid-cols-2 gap-3 lg:grid-cols-4 lg:gap-4 xl:gap-[18px]"
                >
                    {sections.map(({ key, icon: Icon, tone }, index) => {
                        const total = home[key].count;
                        return (
                            <button
                                key={key}
                                type="button"
                                aria-pressed={focus === key}
                                aria-controls="briefing"
                                aria-label={count(total) + ' ' + t(key)}
                                style={{ animationDelay: `${index * 50}ms` }}
                                onClick={() => {
                                    setFiltered(true);
                                    select(selected === key ? null : key);
                                }}
                                className={cn(
                                    'home-count min-w-0 rounded-2xl border px-3.5 py-3.5 text-start transition motion-safe:active:scale-[0.98] motion-reduce:transition-none sm:px-5 sm:py-[18px]',
                                    total ? tone : '[--tone:var(--color-text-muted)]',
                                )}
                            >
                                <span className="flex items-center gap-2 sm:gap-2.5">
                                    <Icon
                                        className="size-[18px] shrink-0 text-[var(--tone)]"
                                        strokeWidth={1.7}
                                        aria-hidden
                                    />
                                    <span className="min-w-0 flex-1 text-sm rtl:text-[15px]">{t(key)}</span>
                                    <ArrowUpRight
                                        className="size-4 shrink-0 text-text-faint max-sm:hidden rtl:-scale-x-100"
                                        strokeWidth={1.7}
                                        aria-hidden
                                    />
                                </span>
                                <span className="mt-2.5 flex items-end justify-between gap-3 sm:mt-3">
                                    <span className="text-[2rem] leading-tight font-[300] tabular-nums sm:text-[2.5rem] ltr:tracking-[-0.04em]">
                                        {count(total)}
                                    </span>
                                    <Sparkline
                                        values={home.trends[key]}
                                        className="mb-1.5 w-[min(55%,7.5rem)] shrink-0"
                                    />
                                </span>
                            </button>
                        );
                    })}
                </div>
                <div
                    data-cascade={!filtered || undefined}
                    className="home-panels mt-3 grid gap-3 lg:mt-4 lg:grid-cols-[minmax(0,1.55fr)_minmax(21rem,1fr)] lg:gap-4 xl:mt-[18px] xl:gap-[18px]"
                >
                    <div id="briefing" className="home-briefing flex min-w-0 flex-col" aria-live="polite">
                        <Fragment key={focus ?? 'all'}>
                            {(focus ? home[focus].count : home.overdue.count + home.today.count) === 0 ? (
                                <section className="home-tile flex flex-col items-center justify-center gap-2 rounded-2xl border px-5 py-8 text-center">
                                    <CircleCheck aria-hidden className="mb-1 size-7 text-accent" strokeWidth={1.5} />
                                    <h2 className="text-xl font-normal first-letter:uppercase">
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
                        </Fragment>
                    </div>
                    <Week home={home} today={today} />
                    {supporting.length > 0 && (
                        <div
                            className={cn(
                                'home-support col-span-full grid min-w-0 gap-3 lg:gap-4 xl:gap-[18px]',
                                supporting.length > 1 && 'md:grid-cols-2',
                            )}
                        >
                            {supporting.map((key) => (
                                <Stream key={key} compact section={key} home={home} today={today} />
                            ))}
                        </div>
                    )}
                    {home.decisions.items.length > 0 && (
                        <div className="col-span-full min-w-0">
                            <Decisions decisions={home.decisions} />
                        </div>
                    )}
                    {quiet && (
                        <section className="home-tile col-span-full rounded-2xl border p-4 sm:p-5">
                            <h2 className="text-[1.1875rem] font-normal">{t('quickActions')}</h2>
                            <div className="mt-4 grid grid-cols-2 gap-3 md:grid-cols-4">
                                {shortcuts.map(({ href, icon: Icon, label }) => (
                                    <Link
                                        key={href}
                                        href={href}
                                        className={cn(
                                            buttonClass('outline'),
                                            'h-auto px-2 py-3 text-center font-normal whitespace-normal rtl:text-base',
                                        )}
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

/** HOME-B19: on a phone, today's progress is a panel as wide as the counters below it. */
const progressPanel =
    'home-progress flex shrink-0 items-center gap-3 sm:gap-[18px] lg:me-[2%] max-sm:rounded-2xl max-sm:px-3.5 max-sm:py-3';
const progressText =
    'grid gap-0.5 text-sm sm:text-[15px] max-sm:flex max-sm:min-w-0 max-sm:flex-1 max-sm:flex-wrap max-sm:items-baseline max-sm:justify-between max-sm:gap-x-3';

/** HOME-B22: a day with nothing due has no progress, so the ring's place says so, with the empty lists' picture made small. */
function NothingToday({ overdue }: { overdue: number }) {
    const t = useTranslations('home');

    return (
        <div className={progressPanel}>
            <CalendarCheck className="size-[18px] shrink-0 text-accent sm:hidden" strokeWidth={1.7} aria-hidden />
            <svg
                viewBox="0 0 100 100"
                fill="none"
                className="size-[112px] shrink-0 text-text max-sm:hidden rtl:-scale-x-100"
                aria-hidden
            >
                <g stroke="currentColor" strokeWidth="0.8">
                    <circle cx="50" cy="50" r="49" opacity="0.1" />
                    <circle cx="50" cy="50" r="41" opacity="0.18" />
                </g>
                {[22, 63].map((y) => (
                    <g key={y} opacity="0.55">
                        <rect x="22" y={y} width="56" height="15" rx="4.5" fill="var(--glass)" />
                        <rect x="22" y={y} width="56" height="15" rx="4.5" stroke="currentColor" strokeOpacity="0.2" />
                        <circle cx="30.5" cy={y + 7.5} r="3.8" fill="currentColor" fillOpacity="0.14" />
                        <path
                            d={`M39 ${y + 5.7}h26M39 ${y + 10}h16`}
                            stroke="currentColor"
                            strokeOpacity="0.22"
                            strokeWidth="1.8"
                            strokeLinecap="round"
                        />
                    </g>
                ))}
                <rect x="15" y="40" width="70" height="20" rx="6" fill="var(--color-surface-raised)" />
                <rect x="15" y="40" width="70" height="20" rx="6" stroke="var(--color-accent)" strokeOpacity="0.6" />
                <circle cx="26" cy="50" r="6" fill="var(--color-accent)" fillOpacity="0.18" />
                <path
                    d="M23 47.7h6v5.6h-6zM23 49.7h6M24.7 46.5v1.6M27.3 46.5v1.6"
                    stroke="var(--color-accent)"
                    strokeWidth="0.9"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                />
                <path
                    d="M38 47.4h33M38 52.8h21"
                    stroke="currentColor"
                    strokeOpacity="0.3"
                    strokeWidth="2.1"
                    strokeLinecap="round"
                />
            </svg>
            <span className={progressText}>
                {t('quiet_today')}
                <span className="text-meta text-text-muted">
                    {overdue ? t('headline_overdue', { count: overdue }) : t('nothingTodayDetail')}
                </span>
            </span>
        </div>
    );
}

const sparks = Array.from({ length: 14 }, (_, index) => (index * 360) / 14);

/** HOME-B21: true from the first time today's work is seen finished, once a day in this browser. */
function useCelebration(complete: boolean, today: string) {
    const [celebrating, setCelebrating] = useState(false);
    useEffect(() => {
        if (!complete) return setCelebrating(false);
        try {
            if (localStorage.getItem('enan.home.celebrated') === today) return;
            localStorage.setItem('enan.home.celebrated', today);
        } catch {
            // Without storage the day could not be remembered, and the moment would repeat on every visit.
            return;
        }
        setCelebrating(true);
    }, [complete, today]);

    return celebrating;
}

/** HOME-B19: how much of the work due today is done. */
function Progress({ done, total, overdue, today }: { done: number; total: number; overdue: number; today: string }) {
    const t = useTranslations('home');
    const format = useFormatter();
    const complete = total > 0 && done === total;
    const celebrating = useCelebration(complete, today);
    if (!total) return <NothingToday overdue={overdue} />;
    const share = done / total;
    const percent = format.number(share, { style: 'percent', maximumFractionDigits: 0 });

    return (
        <div className={progressPanel}>
            <span
                className={cn(
                    'relative grid size-10 shrink-0 place-items-center text-xs font-[300] tabular-nums sm:size-[98px] sm:text-[22px]',
                    !complete && 'max-sm:hidden',
                )}
            >
                <svg
                    viewBox="0 0 100 100"
                    data-celebrating={celebrating || undefined}
                    className="home-dial absolute inset-0 size-full -rotate-90 overflow-visible"
                    aria-hidden
                >
                    <defs>
                        <linearGradient id="home-dial" x1="0" y1="0" x2="1" y2="1">
                            <stop stopColor="var(--curve-to)" />
                            <stop offset="1" stopColor="var(--curve-from)" />
                        </linearGradient>
                    </defs>
                    <g fill="none" strokeWidth="4.5" strokeLinecap="round">
                        <circle cx="50" cy="50" r="43" className="stroke-text/[0.17]" />
                        {done > 0 && (
                            <circle
                                cx="50"
                                cy="50"
                                r="43"
                                stroke="url(#home-dial)"
                                pathLength="100"
                                strokeDasharray={`${share * 100} 100`}
                            />
                        )}
                        {complete && (
                            <path
                                d="M34 51.5 45.5 63 67 39"
                                transform="rotate(90 50 50)"
                                strokeLinejoin="round"
                                stroke="var(--curve-to)"
                                pathLength="1"
                                className="home-dial-check"
                            />
                        )}
                        {celebrating && (
                            <>
                                <circle cx="50" cy="50" r="43" stroke="var(--curve-to)" className="home-dial-wave" />
                                {sparks.map((angle, index) => (
                                    <g key={angle} transform={`rotate(${angle} 50 50)`}>
                                        <circle
                                            cx="50"
                                            cy="3"
                                            r={index % 2 ? 1.5 : 2.4}
                                            fill={index % 2 ? 'var(--color-text)' : 'var(--curve-to)'}
                                            className="home-dial-spark"
                                        />
                                    </g>
                                ))}
                            </>
                        )}
                    </g>
                </svg>
                {complete ? <span className="sr-only">{percent}</span> : percent}
            </span>
            <span className={progressText}>
                {t(complete ? 'progressComplete' : 'progress')}
                <span className="text-meta text-text-muted">{t('progressDetail', { done, total })}</span>
                {!complete && (
                    <span className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-text/10 sm:hidden" aria-hidden>
                        <span
                            className="block h-full rounded-full bg-linear-to-r from-[var(--curve-from)] to-[var(--curve-to)] rtl:bg-linear-to-l"
                            style={{ width: `${share * 100}%` }}
                        />
                    </span>
                )}
            </span>
        </div>
    );
}
