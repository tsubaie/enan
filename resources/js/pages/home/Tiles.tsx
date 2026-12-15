import { Link } from '@inertiajs/react';
import { ChevronRight, UserX } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { CountCircle } from '@/components/CountCircle';
import { Avatar } from '@/components/Avatar';
import { cn } from '@/lib/cn';
import { atUtc, dayValue } from '@/lib/days';
import { useCount, usePlainDate } from '@/lib/format';
import { KpiChange } from '@/pages/kpis/KpiCard';
import { useKpiLabels } from '@/pages/kpis/labels';
import type { Kpi } from '@/pages/kpis/types';
import { TaskToggle } from '@/pages/tasks/TaskToggle';
import type { Task } from '@/pages/tasks/types';

import { links, type Holder, type HomeSummary, type TaskBand } from './types';

const daysBetween = (from: string, to: string) => Math.round((dayValue(to) - dayValue(from)) / 86_400_000);

function Tile({ children }: { children: ReactNode }) {
    return (
        <section className="home-tile flex min-w-0 flex-col rounded-2xl border bg-surface p-4 sm:p-5">
            {children}
        </section>
    );
}

function CountBadge({ value, overdue = false }: { value: number; overdue?: boolean }) {
    const count = useCount();
    return (
        <CountCircle
            tone={overdue ? 'danger' : undefined}
            className={cn('h-6 min-w-6 text-sm font-medium', !overdue && 'bg-text/[0.07]')}
        >
            {count(value)}
        </CountCircle>
    );
}

function TileHead({ title, count, href }: { title: string; count: number; href?: string }) {
    const t = useTranslations('home');

    return (
        <div className="flex min-h-8 items-center justify-between gap-3">
            <div className="flex min-w-0 items-center gap-2">
                <h2 className="min-w-0 text-start text-xl leading-8 font-semibold text-balance">{title}</h2>
                <CountBadge value={count} />
            </div>
            {href && (
                <Link
                    aria-label={`${t('viewAll')} · ${title}`}
                    className="home-hit inline-flex items-center gap-1 shrink-0 text-sm font-medium text-accent transition-colors duration-150 hover:text-accent hover:underline focus-visible:text-accent dark:text-accent"
                    href={href}
                >
                    {t('viewAll')}
                    <ChevronRight className="size-4 rtl:-scale-x-100" aria-hidden />
                </Link>
            )}
        </div>
    );
}

/** A row: an optional lead in its slot, then the title over a muted line of facts. */
function Row({
    href,
    title,
    lead,
    above,
    strong = false,
    children,
}: {
    href: string;
    title: string;
    lead?: ReactNode;
    above?: ReactNode;
    strong?: boolean;
    children?: ReactNode;
}) {
    return (
        <li>
            <div className="group/row -mx-2 flex items-start gap-3 rounded-lg px-2 py-2.5 transition-colors duration-150 hover:bg-[var(--nav-hover)]">
                {lead !== undefined && <span className="grid size-7 shrink-0 place-items-center">{lead}</span>}
                <Link href={href} title={title} className="relative min-w-0 flex-1 pe-4">
                    <ChevronRight
                        aria-hidden
                        className="absolute end-0 top-1/2 size-4 -translate-y-1/2 text-accent opacity-0 transition-opacity group-hover/row:opacity-100 group-focus-within/row:opacity-100 rtl:-scale-x-100"
                    />
                    {above}
                    <span
                        className={cn(
                            'home-title text-[17px] leading-relaxed text-text',
                            strong ? 'font-medium' : 'font-normal',
                        )}
                    >
                        <bdi>{title}</bdi>
                    </span>
                    <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-sm text-text-muted rtl:leading-6">
                        {children}
                    </span>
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

    return <>{t.rich('daysLate', { count, n: (chunks) => <span className="text-danger">{chunks}</span> })}</>;
}

function TaskLine({ task, today, band }: { task: Task; today: string; band: 'overdue' | 'today' }) {
    const late = band === 'overdue' && task.due_date ? daysBetween(task.due_date, today) : 0;

    return (
        <Row
            href={links.task(task.id)}
            title={task.title}
            // Its click must not open the row, so the check sits beside the link rather than in it.
            lead={<TaskToggle task={task} list="home" />}
        >
            {task.committee && <Fact>{task.committee.name}</Fact>}
            {late > 0 && (
                <Fact>
                    <DaysLate count={late} />
                </Fact>
            )}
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
                title={t('priorities')}
                count={filter ? home[filter].count : home.overdue.count + home.today.count}
                href={filter === 'today' ? links.day(today) : filter === 'overdue' ? links.overdue : links.today}
            />
            {bands.map((key) => {
                const band: TaskBand = home[key];

                return (
                    <div key={key} className="mt-2">
                        <p
                            className={cn(
                                'flex flex-wrap items-center gap-2 py-1 text-sm font-medium rtl:text-nav text-text-muted after:h-px after:flex-1 after:bg-border',
                                key === 'overdue' && 'text-danger',
                            )}
                        >
                            <Link className="hover:underline" href={key === 'today' ? links.day(today) : links.overdue}>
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
                        <ul className="divide-y divide-border/70">
                            {band.items.map((task) => (
                                <TaskLine key={task.id} task={task} today={today} band={key} />
                            ))}
                        </ul>
                    </div>
                );
            })}
        </Tile>
    );
}

export function Week({ home, today }: { home: HomeSummary; today: string }) {
    const t = useTranslations('home');
    const format = useFormatter();
    const count = useCount();
    const due = home.week.reduce((total, day) => total + day.count, 0);
    const peak = Math.max(1, ...home.week.map((day) => day.count));
    const datePart = (
        date: string,
        options: { weekday: 'short' | 'narrow' } | { day: 'numeric' } | { dateStyle: 'full' },
    ) => format.dateTime(atUtc(date), { ...options, timeZone: 'UTC', calendar: 'gregory' });

    return (
        <Tile>
            <div className="flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-xl font-semibold">{t('week')}</h2>
                <span className="text-sm text-text-muted">{t('weekDue', { count: due })}</span>
            </div>
            <ul className="@container mt-2 grid grid-cols-7 gap-1">
                {home.week.map(({ date, count: amount }) => (
                    <li key={date} className="min-w-0">
                        <Link
                            href={links.day(date)}
                            aria-current={date === today ? 'date' : undefined}
                            aria-label={datePart(date, { dateStyle: 'full' }) + ' · ' + t('due', { count: amount })}
                            className="group flex flex-col items-center rounded-xl py-2 text-xs rtl:leading-6 text-text-muted hover:bg-surface-raised aria-[current=date]:bg-accent-soft aria-[current=date]:text-accent"
                        >
                            <span className="text-sm font-medium tabular-nums">{count(amount)}</span>
                            <span className="my-1 flex h-12 w-3 items-end rounded bg-text/[0.045] sm:w-4" aria-hidden>
                                {amount > 0 && (
                                    <span
                                        className={cn(
                                            'w-full rounded-sm',
                                            amount === peak ? 'bg-accent' : 'bg-accent/60 group-hover:bg-accent',
                                        )}
                                        style={{ height: Math.max(4, (100 * amount) / peak) + '%' }}
                                    />
                                )}
                            </span>
                            <span className="rtl:@max-[22rem]:hidden">{datePart(date, { weekday: 'short' })}</span>
                            <span className="hidden rtl:@max-[22rem]:inline">
                                {datePart(date, { weekday: 'narrow' })}
                            </span>
                            <span className="text-sm text-text">{datePart(date, { day: 'numeric' })}</span>
                        </Link>
                    </li>
                ))}
            </ul>
        </Tile>
    );
}

type StreamKey = 'waiting' | 'kpis';

/** One section as a tile: its head, then up to five rows with hairlines between them. */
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
    const limit = compact ? 3 : 5;

    return (
        <Tile>
            <TileHead
                title={t(section)}
                count={home[section].count}
                href={section === 'waiting' ? links.waiting() : links.kpis}
            />
            <ul
                className={cn(
                    'mt-2 divide-y divide-border/70',
                    compact &&
                        section === 'kpis' &&
                        home.kpis.items.length > 1 &&
                        'lg:grid lg:grid-cols-2 lg:gap-x-6 lg:divide-y-0 lg:[&>li:nth-child(n+3)]:border-t lg:[&>li:last-child:nth-child(odd)]:col-span-full',
                )}
            >
                {section === 'waiting'
                    ? shownHolders(home.waiting.holders, limit).map((holder) => (
                          <HolderRow key={holder.person?.id ?? 'unassigned'} holder={holder} today={today} />
                      ))
                    : home.kpis.items.slice(0, limit).map((kpi) => <KpiRow key={kpi.id} today={today} kpi={kpi} />)}
            </ul>
        </Tile>
    );
}

// HOME-B10: the "No one assigned" row always comes last, so a short list keeps it in place of a named holder.
export function shownHolders(holders: Holder[], limit: number): Holder[] {
    const unassigned = holders.at(-1);

    if (holders.length <= limit || !unassigned || unassigned.person !== null) {
        return holders.slice(0, limit);
    }

    return [...holders.slice(0, limit - 1), unassigned];
}

/** HOME-B10: a chase list, one row per person holding the work. */
function HolderRow({ holder, today }: { holder: Holder; today: string }) {
    const t = useTranslations('home');
    const date = usePlainDate();
    const late = holder.earliest ? daysBetween(holder.earliest, today) : 0;
    const { person } = holder;
    const facts: ReactNode[] = [
        <Fact key="holding">{t('holding', { count: holder.count })}</Fact>,
        holder.late > 0 && (
            <Fact key="late" className="font-normal text-danger">
                {t('lateOpen', { count: holder.late })}
            </Fact>
        ),
        holder.earliest && (
            <Fact key="date">
                {late > 0 ? <DaysLate count={late} /> : t('earliestDue', { date: date(holder.earliest) })}
            </Fact>
        ),
    ].filter(Boolean);

    return (
        <Row
            href={links.waiting(person?.id)}
            title={person?.name ?? t('unassigned')}
            strong={true}
            lead={
                person ? (
                    <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="xs" />
                ) : (
                    <span
                        aria-hidden={true}
                        className="inline-flex size-6 shrink-0 items-center justify-center rounded-full border border-dashed text-text-muted"
                    >
                        <UserX className="size-3" />
                    </span>
                )
            }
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
            above={
                <span
                    className={cn(
                        'kpi-status mb-1.5 inline-flex rounded-full px-2 py-0.5 text-xs font-normal',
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
            <TileHead title={t('decisions')} count={decisions.count} />
            {decisions.count > decisions.items.length && <p className="mt-1 text-sm text-text-muted">{t('oldest')}</p>}
            <ul className="mt-2 divide-y divide-border/70">
                {decisions.items.map((decision) => (
                    <li key={decision.id}>
                        <Link
                            href={links.decision(decision)}
                            className="-mx-2 flex items-center gap-3 rounded-lg px-2 py-3 hover:bg-[var(--nav-hover)]"
                        >
                            <span className="grid min-w-0 flex-1 gap-0.5">
                                <bdi className="home-title text-[17px] leading-relaxed wrap-anywhere">
                                    {decision.title}
                                </bdi>
                                <span className="flex min-w-0 flex-wrap justify-between gap-x-3 text-sm text-text-muted">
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
