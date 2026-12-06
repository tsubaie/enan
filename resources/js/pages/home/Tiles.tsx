import { Link } from '@inertiajs/react';
import { Check, ChevronRight, UserX } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { cn } from '@/lib/cn';
import { atUtc, dayValue } from '@/lib/days';
import { useCount, usePlainDate } from '@/lib/format';
import type { Committee } from '@/pages/committees/types';
import { useKpiLabels } from '@/pages/kpis/labels';
import type { Kpi } from '@/pages/kpis/types';
import type { Note } from '@/pages/notes/types';
import { TaskToggle } from '@/pages/tasks/TaskToggle';
import type { Task } from '@/pages/tasks/types';

import { links, type Holder, type HomeSummary, type TaskBand } from './types';

// Ported from Enan's home widgets (HOME-B01, B09, B10, B14, B15): every block is one glass tile
// with one head, and rows lead with their check or face in one 28 px slot so titles align.

const daysBetween = (from: string, to: string) => Math.round((dayValue(to) - dayValue(from)) / 86_400_000);

export function Tile({ children, className }: { children: ReactNode; className?: string | undefined }) {
    return (
        <section
            className={cn(
                'home-tile entity-glass glass-static flex min-w-0 flex-col rounded-2xl border bg-bg/50 p-5',
                className,
            )}
        >
            {children}
        </section>
    );
}

function TileHead({
    title,
    count,
    href,
    quiet = false,
}: {
    title: string;
    count: number;
    href: string;
    quiet?: boolean;
}) {
    const t = useTranslations('home');
    const format = useCount();

    return (
        <div className="flex h-7 items-center justify-between gap-4">
            <div className="flex min-w-0 items-baseline gap-x-3">
                <h2
                    className={cn(
                        'min-w-0 truncate text-start text-heading leading-7 font-normal',
                        quiet && 'text-text-muted',
                    )}
                >
                    {title}
                </h2>
                <span key={count} className="count-tick shrink-0 text-sm font-light tabular-nums text-text-muted">
                    {format(count)}
                </span>
            </div>
            <Link
                className="home-hit shrink-0 text-xs font-light text-text-muted transition-colors duration-150 hover:text-accent focus-visible:text-accent"
                href={href}
            >
                {t('viewAll')}
            </Link>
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
            <div className="-mx-2 my-0.5 flex items-start gap-3 rounded-lg px-2 py-2.5 transition-colors duration-150 hover:bg-[var(--nav-hover)]">
                {lead !== undefined && <span className="grid size-7 shrink-0 place-items-center">{lead}</span>}
                <Link href={href} title={title} className="min-w-0 flex-1">
                    {above}
                    <span
                        className={cn(
                            'home-title text-nav leading-snug text-text',
                            strong ? 'font-medium' : 'font-normal',
                        )}
                    >
                        <bdi>{title}</bdi>
                    </span>
                    <span className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-meta font-light text-text-muted">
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
export function Actions({ home, today, className }: { home: HomeSummary; today: string; className?: string }) {
    const t = useTranslations('home');
    const count = useCount();
    const bands = (['overdue', 'today'] as const).filter((key) => home[key].count > 0);

    return (
        <Tile className={className}>
            <TileHead title={t('actions')} count={home.overdue.count + home.today.count} href={links.today} />
            {bands.map((key) => {
                const band: TaskBand = home[key];

                return (
                    <div key={key} className="mt-3">
                        <p className="flex flex-wrap items-baseline gap-x-1.5 pt-1 pb-1 text-xs font-light text-text-muted">
                            <span>{t(key)}</span>
                            <span aria-hidden={true}>·</span>
                            <span key={band.count} className="count-tick tabular-nums">
                                {count(band.count)}
                            </span>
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

/** HOME-B14: the week ahead as seven even columns, with what is late as a capsule in the head. */
export function Week({ home, today, className }: { home: HomeSummary; today: string; className?: string }) {
    const t = useTranslations('home');
    const format = useFormatter();
    const due = home.week.reduce((sum, day) => sum + day.count, 0);
    const overdue = home.overdue.count;
    const day = (date: string, part: 'weekday' | 'day') =>
        format.dateTime(atUtc(date), {
            ...(part === 'weekday' ? { weekday: 'short' } : { day: 'numeric' }),
            calendar: 'gregory',
            timeZone: 'UTC',
        });

    return (
        <Tile className={cn('home-lead', className)}>
            <div className="flex min-h-7 flex-wrap items-center justify-between gap-x-4 gap-y-2">
                <h2 className="flex min-w-0 flex-wrap items-baseline gap-x-3 text-start text-heading leading-7 font-normal">
                    <span className="truncate">{t('week')}</span>
                    <span key={due} className="count-tick shrink-0 text-sm font-light tabular-nums text-text-muted">
                        {t('weekDue', { count: due })}
                    </span>
                </h2>
                <div className="flex items-center gap-4">
                    {overdue > 0 && (
                        <Link
                            href={links.overdue}
                            className="home-hit inline-flex shrink-0 items-center rounded-full bg-danger-soft px-2.5 py-0.5 text-xs tabular-nums text-danger hover:underline"
                        >
                            <span key={overdue} className="count-tick">
                                {t('weekOverdue', { count: overdue })}
                            </span>
                        </Link>
                    )}
                    <Link
                        className="home-hit inline-flex shrink-0 items-center gap-1 text-xs font-light text-accent hover:underline"
                        href={links.today}
                    >
                        {t('openWeek')}
                        <ChevronRight className="size-3 rtl:-scale-x-100" aria-hidden={true} />
                    </Link>
                </div>
            </div>
            {due > 0 && (
                <ul className="mt-4 grid grid-cols-7 gap-1 sm:gap-2">
                    {home.week.map(({ date, count }) => {
                        const isToday = date === today;

                        return (
                            <li key={date} aria-current={isToday ? 'date' : undefined} className="min-w-0">
                                <Link
                                    href={links.day(date)}
                                    className={cn(
                                        'flex h-full min-h-11 min-w-0 flex-col items-center gap-0.5 rounded-2xl px-1 py-2.5 text-center transition-colors duration-150',
                                        isToday ? 'bg-accent-soft' : 'hover:bg-[var(--nav-hover)]',
                                    )}
                                >
                                    <span
                                        className={cn(
                                            'max-w-full truncate text-xs',
                                            isToday ? 'text-text' : 'text-text-muted',
                                        )}
                                    >
                                        {day(date, 'weekday')}
                                    </span>
                                    <span
                                        className={cn(
                                            'text-nav leading-7 tabular-nums',
                                            isToday ? 'font-medium text-accent' : 'font-light text-text',
                                        )}
                                    >
                                        {day(date, 'day')}
                                    </span>
                                    <span
                                        key={count}
                                        className={cn(
                                            'count-tick max-w-full truncate text-xs tabular-nums',
                                            count > 0 ? 'font-normal text-text' : 'font-light text-text-muted',
                                        )}
                                    >
                                        {t('due', { count })}
                                    </span>
                                </Link>
                            </li>
                        );
                    })}
                </ul>
            )}
        </Tile>
    );
}

export type StreamKey = 'waiting' | 'kpis' | 'committees' | 'notes';

/** One section as a tile: its head, then up to five rows with hairlines between them. */
export function Stream({
    section,
    home,
    today,
    className,
}: {
    section: StreamKey;
    home: HomeSummary;
    today: string;
    className?: string;
}) {
    const t = useTranslations('home');
    const heads = {
        waiting: { count: home.waiting.count, href: links.waiting() },
        kpis: { count: home.kpis.count, href: links.kpis },
        committees: { count: home.committees.count, href: links.committees },
        notes: { count: home.notes.count, href: links.notes },
    };

    return (
        <Tile className={className}>
            <TileHead title={t(section)} {...heads[section]} quiet={section === 'notes'} />
            <ul className="mt-2 divide-y divide-border/70">
                {section === 'waiting' &&
                    home.waiting.holders.map((holder) => (
                        <HolderRow key={holder.person?.id ?? 'unassigned'} holder={holder} today={today} />
                    ))}
                {section === 'kpis' && home.kpis.items.map((kpi) => <KpiRow key={kpi.id} kpi={kpi} />)}
                {section === 'committees' &&
                    home.committees.items.map((committee) => <CommitteeRow key={committee.id} committee={committee} />)}
                {section === 'notes' && home.notes.items.map((note) => <NoteRow key={note.id} note={note} />)}
            </ul>
        </Tile>
    );
}

export const itemsOf = (home: HomeSummary, section: StreamKey) =>
    section === 'waiting' ? home.waiting.holders.length : home[section].items.length;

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
function KpiRow({ kpi }: { kpi: Kpi }) {
    const t = useTranslations('home');
    const k = useTranslations('kpis');
    const labels = useKpiLabels();
    const { status, achievement } = kpi.meta;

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
            <Fact>
                {achievement !== null ? t('ofTarget', { percent: labels.percent(achievement) }) : k('noReading')}
            </Fact>
        </Row>
    );
}

/** HOME-B09: how far a committee has got, in the compact form the row's other facts use. */
function CommitteeRow({ committee }: { committee: Committee }) {
    const t = useTranslations('home');
    const count = useCount();
    const { open, completed, overdue } = committee.stats;
    const total = open + completed;

    return (
        <Row href={links.committee(committee.id)} title={committee.name}>
            {committee.ownership && <Fact>{committee.ownership}</Fact>}
            <Fact>{t('openWork', { count: open })}</Fact>
            {overdue > 0 && <Fact className="font-normal text-danger">{t('lateOpen', { count: overdue })}</Fact>}
            {total > 0 && (
                <span className="inline-flex items-center gap-1.5 text-text-muted">
                    <Check className="size-3 shrink-0 text-accent" aria-hidden={true} />
                    <span aria-hidden={true} className="h-1 w-10 overflow-hidden rounded-full bg-border">
                        <span className="block h-full bg-accent" style={{ width: `${(completed / total) * 100}%` }} />
                    </span>
                    <span className="tabular-nums">
                        {count(completed)}/{count(total)}
                    </span>
                </span>
            )}
        </Row>
    );
}

function NoteRow({ note }: { note: Note }) {
    const date = usePlainDate();

    return (
        <Row href={links.note(note.id)} title={note.title}>
            {note.committee && <Fact>{note.committee.name}</Fact>}
            <Fact>{date(note.note_date)}</Fact>
        </Row>
    );
}
