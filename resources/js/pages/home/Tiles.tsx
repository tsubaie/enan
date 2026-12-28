import { Link } from '@inertiajs/react';
import {
    ArrowRight,
    CalendarDays,
    ChartColumn,
    ChevronRight,
    Gavel,
    ListChecks,
    type LucideIcon,
    Target,
    UsersRound,
} from 'lucide-react';
import { Fragment, useRef, type CSSProperties, type MouseEvent, type ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { CountCircle } from '@/components/CountCircle';
import { useMoreBelow } from '@/components/use-more-below';
import { cn } from '@/lib/cn';
import { atUtc, dayValue } from '@/lib/days';
import { useCount, usePlainDate } from '@/lib/format';
import { KpiChange } from '@/pages/kpis/KpiCard';
import { useKpiLabels } from '@/pages/kpis/labels';
import type { Kpi } from '@/pages/kpis/types';
import { TaskToggle } from '@/pages/tasks/TaskToggle';
import type { Task } from '@/pages/tasks/types';

import { links, type HomeSummary, type TaskBand } from './types';

const daysBetween = (from: string, to: string) => Math.round((dayValue(to) - dayValue(from)) / 86_400_000);

function Tile({ children }: { children: ReactNode }) {
    return (
        <section className="home-tile flex min-w-0 flex-col rounded-2xl border px-4 pb-2.5 sm:px-[23px]">
            {children}
        </section>
    );
}

/** HOME-B15: a panel's rows, scrolling inside it from 1024 px; below that the first few stand in the page. */
function Rows({ children, className }: { children: ReactNode; className?: string }) {
    const box = useRef<HTMLDivElement>(null);
    const more = useMoreBelow(box);

    return (
        <div ref={box} data-more={more || undefined} className={cn('home-scroll -mx-3 px-3', className)}>
            <div>{children}</div>
        </div>
    );
}

function CountBadge({ value, overdue = false }: { value: number; overdue?: boolean }) {
    const count = useCount();
    return (
        <CountCircle
            tone={overdue ? 'danger' : undefined}
            current
            className="h-[22px] min-w-[22px] rounded-md font-medium"
        >
            {count(value)}
        </CountCircle>
    );
}

function TileHead({
    icon: Icon,
    title,
    count,
    href,
}: {
    icon: LucideIcon;
    title: string;
    count?: number;
    href?: string;
}) {
    const t = useTranslations('home');

    return (
        <div className="flex min-h-[58px] items-center gap-2.5 border-b py-3 sm:min-h-[66px]">
            <Icon className="size-[21px] shrink-0 text-accent" strokeWidth={1.5} aria-hidden />
            <h2 className="min-w-0 text-start text-base font-normal text-balance sm:text-[1.1875rem] ltr:tracking-[-0.025em]">
                {title}
            </h2>
            {count !== undefined && <CountBadge value={count} />}
            {href && (
                <Link
                    aria-label={`${t('viewAll')} · ${title}`}
                    className="home-hit ms-auto inline-flex shrink-0 items-center gap-1.5 text-meta text-accent hover:underline rtl:text-sm"
                    href={href}
                >
                    {t('viewAll')}
                    <ArrowRight className="size-[15px] rtl:-scale-x-100" aria-hidden />
                </Link>
            )}
        </div>
    );
}

/** The browser's own tooltip, only for a title too long for its two lines. */
function nameIfCut({ currentTarget: link }: MouseEvent<HTMLElement>) {
    const name = link.querySelector('.home-title');

    link.title = name && name.scrollHeight > name.clientHeight ? (name.textContent ?? '') : '';
}

/** A row: an optional lead in its slot, the title over a muted line of facts, and one fact at the end. */
function Row({
    href,
    title,
    lead,
    end,
    late = false,
    children,
}: {
    href: string;
    title: string;
    lead?: ReactNode;
    end?: ReactNode;
    /** An overdue task is lit in red under the pointer. */
    late?: boolean;
    children?: ReactNode;
}) {
    return (
        <li>
            <div
                className={cn(
                    'home-row -mx-2 my-1 flex items-center gap-2.5 rounded-xl px-2',
                    late && '[--tone:var(--danger)]',
                )}
            >
                {lead !== undefined && <span className="-ms-[11px] -me-2 shrink-0">{lead}</span>}
                <Link
                    href={href}
                    onMouseEnter={nameIfCut}
                    className="flex min-h-[50px] min-w-0 flex-1 flex-wrap items-center justify-between gap-x-4 gap-y-1 py-2"
                >
                    <span className="grid min-w-0 flex-[1_1_12rem] gap-0.5">
                        <span className="home-title text-[15px] leading-normal rtl:text-base">
                            <bdi>{title}</bdi>
                        </span>
                        <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-meta text-text-muted empty:hidden rtl:leading-6">
                            {children}
                        </span>
                    </span>
                    {end && <span className="shrink-0 text-meta text-text-muted">{end}</span>}
                </Link>
            </div>
        </li>
    );
}

function Fact({ children, className }: { children: ReactNode; className?: string }) {
    return <bdi className={cn('min-w-0 truncate tabular-nums', className)}>{children}</bdi>;
}

function DaysLate({ count }: { count: number }) {
    const t = useTranslations('home');

    return <span className="text-danger">{t.rich('daysLate', { count, n: (chunks) => chunks })}</span>;
}

function TaskLine({ task, today, band }: { task: Task; today: string; band: 'overdue' | 'today' }) {
    const common = useTranslations('common');
    const late = band === 'overdue' && task.due_date ? daysBetween(task.due_date, today) : 0;

    return (
        <Row
            href={links.task(task.id)}
            title={task.title}
            // Its click must not open the row, so the check sits beside the link rather than in it.
            lead={<TaskToggle task={task} list="home" />}
            late={band === 'overdue'}
            end={band === 'today' ? common('today') : late > 0 && <DaysLate count={late} />}
        >
            {task.committee && <Fact>{task.committee.name}</Fact>}
        </Row>
    );
}

/** HOME-B01: overdue and due today are one question, so one tile with two bands. */
export function Actions({
    home,
    today,
    filter,
}: {
    home: HomeSummary;
    today: string;
    filter: 'today' | 'overdue' | null;
}) {
    const t = useTranslations('home');
    const bands = (['overdue', 'today'] as const).filter((key) => (!filter || filter === key) && home[key].count > 0);

    return (
        <Tile>
            <TileHead
                icon={ListChecks}
                title={t('priorities')}
                count={filter ? home[filter].count : home.overdue.count + home.today.count}
                href={filter === 'today' ? links.day(today) : filter === 'overdue' ? links.overdue : links.today}
            />
            <Rows className="min-h-0 flex-1">
                {bands.map((key) => {
                    const band: TaskBand = home[key];

                    return (
                        <div key={key} className="mt-2">
                            <p
                                className={cn(
                                    'flex flex-wrap items-center gap-2 pt-1 text-meta font-medium text-accent rtl:text-nav',
                                    key === 'overdue' && 'text-danger',
                                )}
                            >
                                <Link
                                    className="hover:underline"
                                    href={key === 'today' ? links.day(today) : links.overdue}
                                >
                                    {t(key)}
                                </Link>
                                <CountBadge value={band.count} overdue={key === 'overdue'} />
                                {band.stale > 0 && (
                                    <>
                                        <span aria-hidden={true}>·</span>
                                        <span className="tabular-nums">{t('staleOverdue', { count: band.stale })}</span>
                                    </>
                                )}
                            </p>
                            <ul className="home-list divide-y divide-border/60">
                                {band.items.map((task) => (
                                    <TaskLine key={task.id} task={task} today={today} band={key} />
                                ))}
                            </ul>
                        </div>
                    );
                })}
            </Rows>
        </Tile>
    );
}

/** HOME-B14: the week's workload, a bar to each day; the whole column is the day's link. */
export function Week({ home, today }: { home: HomeSummary; today: string }) {
    const t = useTranslations('home');
    const common = useTranslations('common');
    const format = useFormatter();
    const count = useCount();
    const due = home.week.reduce((total, day) => total + day.count, 0);
    const most = Math.max(1, ...home.week.map((day) => day.count));
    const busiest = home.week.find((day) => day.count === most);
    const datePart = (
        date: string,
        options:
            | { weekday: 'short' | 'narrow' }
            | { day: 'numeric' }
            | { dateStyle: 'full' }
            | { weekday: 'long'; day: 'numeric'; month: 'short' },
    ) => format.dateTime(atUtc(date), { ...options, timeZone: 'UTC', calendar: 'gregory' });

    return (
        <Tile>
            <TileHead icon={ChartColumn} title={t('week')} />
            <p className="mt-3 text-meta text-text-muted rtl:text-sm">
                {t.rich('weekTotal', {
                    count: due,
                    n: (chunks) => (
                        <span className="me-1 text-[2.125rem] leading-tight font-[300] text-text tabular-nums ltr:tracking-[-0.03em]">
                            {chunks}
                        </span>
                    ),
                })}
            </p>
            <ul className="@container mt-4 flex h-[242px]">
                {home.week.map(({ date, count: amount }, index) => (
                    <li key={date} className="min-w-0 flex-1">
                        <Link
                            href={links.day(date)}
                            aria-current={date === today ? 'date' : undefined}
                            aria-label={datePart(date, { dateStyle: 'full' }) + ' · ' + t('due', { count: amount })}
                            data-peak={amount === most || undefined}
                            data-empty={amount === 0 || undefined}
                            style={{ '--share': amount / most, '--order': index } as CSSProperties}
                            className="home-day flex h-full flex-col items-center justify-end rounded-xl pb-1.5 text-xs text-text-muted outline-none hover:text-text aria-[current=date]:text-accent"
                        >
                            <span className="home-figure relative mb-2 rounded-full px-2.5 py-0.5 text-meta tabular-nums">
                                {count(amount)}
                            </span>
                            <i aria-hidden className="home-bar mb-2.5 rounded-full" />
                            {date === today ? (
                                <span className="max-w-full truncate">{common('today')}</span>
                            ) : (
                                <>
                                    <span className="rtl:@max-[24rem]:hidden">
                                        {datePart(date, { weekday: 'short' })}
                                    </span>
                                    <span className="hidden rtl:@max-[24rem]:inline">
                                        {datePart(date, { weekday: 'narrow' })}
                                    </span>
                                </>
                            )}
                            <span className="text-sm">{datePart(date, { day: 'numeric' })}</span>
                        </Link>
                    </li>
                ))}
            </ul>
            {busiest && (
                <div className="mt-4 border-t py-2.5">
                    <Link
                        href={links.day(busiest.date)}
                        className="home-row -mx-2 flex items-center gap-3 rounded-xl px-2 py-2"
                    >
                        <span className="grid size-10 shrink-0 place-items-center rounded-[10px] bg-accent-soft text-accent">
                            <CalendarDays className="size-5" strokeWidth={1.7} aria-hidden />
                        </span>
                        <span className="grid min-w-0 flex-1 gap-0.5 text-sm">
                            {t('busiest')}
                            <span className="text-meta text-text-muted">
                                {datePart(busiest.date, { weekday: 'long', day: 'numeric', month: 'short' })} ·{' '}
                                {t('due', { count: busiest.count })}
                            </span>
                        </span>
                        <ChevronRight className="size-[18px] shrink-0 text-accent rtl:-scale-x-100" aria-hidden />
                    </Link>
                </div>
            )}
        </Tile>
    );
}

type StreamKey = 'waiting' | 'kpis';

/** One section as a tile: its head, then its rows with hairlines between them. */
export function Stream({
    section,
    home,
    today,
    compact = false,
}: {
    section: StreamKey;
    home: HomeSummary;
    today: string;
    compact?: boolean;
}) {
    const t = useTranslations('home');

    return (
        <Tile>
            <TileHead
                icon={section === 'waiting' ? UsersRound : Target}
                title={t(section)}
                count={home[section].count}
                href={section === 'waiting' ? links.waiting : links.kpis}
            />
            <Rows className={compact ? 'lg:max-h-[19rem]' : 'min-h-0 flex-1'}>
                <ul className="home-list mt-1 divide-y divide-border/60">
                    {section === 'waiting'
                        ? home.waiting.items.map((task) => <WaitingRow key={task.id} task={task} today={today} />)
                        : home.kpis.items.map((kpi) => <KpiRow key={kpi.id} today={today} kpi={kpi} />)}
                </ul>
            </Rows>
        </Tile>
    );
}

/** HOME-B10: one waiting task, with completion toggle, owner, due date or lateness, and committee. */
function WaitingRow({ task, today }: { task: Task; today: string }) {
    const t = useTranslations('home');
    const date = usePlainDate();
    const owner = task.owner && !task.owner.deleted ? task.owner : null;
    const late = task.band === 'overdue' && task.due_date ? daysBetween(task.due_date, today) : 0;
    const facts: ReactNode[] = [
        owner ? (
            <span key="owner" className="inline-flex min-w-0 items-center gap-1.5 font-medium text-text/80">
                <Avatar name={owner.full_name} hue={owner.color_hue} letters={owner.initials} size="xs" />
                <bdi className="truncate">{owner.name}</bdi>
            </span>
        ) : (
            <Fact key="owner">{t('unassigned')}</Fact>
        ),
        task.committee && <Fact key="committee">{task.committee.name}</Fact>,
    ].filter(Boolean);
    const due =
        task.due_date &&
        (late > 0 ? (
            <DaysLate count={late} />
        ) : (
            <span className={task.band === 'overdue' ? 'text-danger' : undefined}>
                {task.band === 'overdue' || task.due_date === today ? t('dueToday') : date(task.due_date)}
            </span>
        ));

    return (
        <Row
            href={links.task(task.id)}
            title={task.title}
            lead={<TaskToggle task={task} list="home" />}
            late={task.band === 'overdue'}
            end={due}
        >
            {facts.map((fact, index) => (
                <Fragment key={index}>
                    {index > 0 && <span aria-hidden={true}>·</span>}
                    {fact}
                </Fragment>
            ))}
        </Row>
    );
}

/** A KPI row leads with its state in the scorecard's words and ink (KPIS-B07). */
function KpiRow({ kpi, today }: { kpi: Kpi; today: string }) {
    const t = useTranslations('home');
    const labels = useKpiLabels();
    const k = useTranslations('kpis');
    const { status, value, current, current_date, effective_target } = kpi.meta;

    return (
        <Row
            href={links.kpi(kpi.id)}
            title={kpi.name}
            end={
                <span
                    className={cn(
                        'kpi-status inline-flex rounded-full px-2 py-0.5 text-xs font-normal',
                        labels.chip(status),
                    )}
                >
                    {labels.status(status)}
                </span>
            }
        >
            {value !== null ? (
                <Fact>{t('actual', { value: labels.value(value, kpi.unit) })}</Fact>
            ) : (
                current !== null &&
                current_date && (
                    <Fact>
                        {k('lastReading', {
                            value: labels.value(current, kpi.unit),
                            age: labels.ago(current_date, today),
                        })}
                    </Fact>
                )
            )}
            {effective_target !== null && (
                <Fact>{t('target', { value: labels.value(effective_target, kpi.unit) })}</Fact>
            )}
            <KpiChange kpi={kpi} />
            {kpi.owner && <Fact>{kpi.owner.name}</Fact>}
        </Row>
    );
}

export function Decisions({ decisions }: { decisions: HomeSummary['decisions'] }) {
    const t = useTranslations('home');
    const date = usePlainDate();

    return (
        <Tile>
            <TileHead icon={Gavel} title={t('decisions')} count={decisions.count} />
            {decisions.count > decisions.items.length && <p className="mt-1 text-sm text-text-muted">{t('oldest')}</p>}
            <ul className="home-list mt-1 divide-y divide-border/60">
                {decisions.items.map((decision) => (
                    <li key={decision.id}>
                        <Link
                            href={links.decision(decision)}
                            className="home-row -mx-2 my-1 flex items-center gap-3 rounded-xl px-2 py-2.5"
                        >
                            <span className="grid min-w-0 flex-1 gap-0.5">
                                <bdi className="home-title text-[15px] leading-normal wrap-anywhere rtl:text-base">
                                    {decision.title}
                                </bdi>
                                <span className="flex min-w-0 flex-wrap justify-between gap-x-3 text-meta text-text-muted">
                                    <bdi className="truncate">{decision.committee_name}</bdi>
                                    <time className="tabular-nums" dateTime={decision.decision_date}>
                                        {date(decision.decision_date)}
                                    </time>
                                </span>
                            </span>
                            <ChevronRight aria-hidden className="size-4 shrink-0 text-text-muted rtl:rotate-180" />
                        </Link>
                    </li>
                ))}
            </ul>
        </Tile>
    );
}
