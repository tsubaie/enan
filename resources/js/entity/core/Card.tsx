import { AlarmClock, CalendarClock, Landmark, ListChecks, ListTodo } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { useCount } from '@/lib/format';
import { cn } from '@/lib/cn';

// Ported from Enan's Card: every list card shares one balanced, uniform-height two-zone layout:
// the title (and an optional quiet inline subtitle) at the start, and structured metadata pills at
// the trailing end so columns scan evenly down the list. The card is one button, so nothing in its
// body is a control of its own (EP-B20).
export function CardRow({ children }: { children: ReactNode }) {
    return (
        <span className="flex min-w-0 flex-1 flex-col items-stretch gap-1.5 @3xl:flex-row @3xl:items-center @3xl:justify-between @3xl:gap-4">
            {children}
        </span>
    );
}

export function CardSummary({
    title,
    done,
    description,
    committee,
    children,
}: {
    title: string;
    done?: boolean;
    description?: string | null | undefined;
    committee?: string | undefined;
    children?: ReactNode;
}) {
    const excerpt = description?.replace(/\s+/gu, ' ').trim();
    return (
        <span className="flex min-w-0 flex-1 flex-col gap-1 [&_[data-card-title]]:font-semibold">
            <CardTitle done={done ?? false}>{title}</CardTitle>
            {excerpt && (
                <span
                    dir="auto"
                    className="w-fit max-w-[min(52ch,100%)] truncate text-[13px] font-normal text-text-muted/85"
                >
                    {excerpt}
                </span>
            )}
            {(committee || children) && (
                <CardFacts>
                    {committee && (
                        <span className={cn(cardFact, 'max-w-full shrink')} title={committee}>
                            <Landmark className={cardFactIcon} aria-hidden={true} />
                            <bdi className="truncate">{committee}</bdi>
                        </span>
                    )}
                    {children}
                </CardFacts>
            )}
        </span>
    );
}

export function CardMetadata({
    state,
    stacked = false,
    progress,
    children,
}: {
    state: ReactNode;
    stacked?: boolean;
    progress?: { done: number; total: number; label: string } | undefined;
    children: ReactNode;
}) {
    const checklist = Boolean(progress?.total);
    const FactLine = checklist || stacked ? CardTrailLine : Fragment;
    const StateLine = checklist ? ChecklistState : FactLine;
    return (
        <span
            className={cn(
                'flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1.5 empty:hidden @3xl:max-w-[48%] @3xl:justify-end',
                (checklist || stacked) && '@3xl:flex-col @3xl:items-end',
            )}
        >
            <StateLine>
                {state}
                {progress && <CardProgress {...progress} />}
            </StateLine>
            <FactLine>{children}</FactLine>
        </span>
    );
}

function ChecklistState({ children }: { children: ReactNode }) {
    return (
        <span className="flex w-full flex-wrap items-center gap-2 [&>span:last-child]:ms-auto @3xl:w-auto @3xl:justify-end">
            {children}
        </span>
    );
}

export function CardBody({ children }: { children: ReactNode }) {
    return <span className="flex min-w-0 flex-1 items-baseline gap-2.5 overflow-hidden">{children}</span>;
}

/** One line of a stacked trail; on a narrow card its facts flow into the trail's single wrapping row. */
export function CardTrailLine({ children }: { children: ReactNode }) {
    return (
        <span className="contents empty:hidden @3xl:flex @3xl:flex-wrap @3xl:items-center @3xl:justify-end @3xl:gap-2">
            {children}
        </span>
    );
}

/** `after` sits beside the title on its line; `done` strikes it through. */
export function CardTitle({
    children,
    after,
    done = false,
}: {
    children: ReactNode;
    after?: ReactNode;
    done?: boolean;
}) {
    return (
        <span className="flex max-w-full min-w-0 shrink-0 items-center gap-2">
            <span
                dir="auto"
                data-card-title={true}
                className={cn(
                    'plaintext line-clamp-2 min-w-0 text-[15px] leading-snug font-medium text-text sm:text-sm @3xl:line-clamp-none @3xl:truncate',
                    done && 'text-text-muted line-through',
                )}
            >
                {children}
            </span>
            {after}
        </span>
    );
}

export function CardFacts({ children }: { children: ReactNode }) {
    return (
        <span
            data-card-facts={true}
            className="flex min-w-0 items-center gap-2 text-xs font-normal text-text-muted empty:hidden"
        >
            {children}
        </span>
    );
}

export const cardFact = 'inline-flex min-w-0 shrink-0 items-center gap-1.5 text-xs text-text-muted';
export const cardFactIcon = 'size-3.5 shrink-0';

/** A short label at the card's end: what kind of thing this is, or a tag it carries. */
export function Chip({ children, className }: { children: ReactNode; className?: string }) {
    return (
        <span
            className={cn(
                'inline-flex h-6 max-w-32 shrink-0 items-center gap-1 rounded-full bg-text/[0.06] px-2.5 text-xs text-text-muted ring-1 ring-text/[0.06] ring-inset',
                className,
            )}
        >
            {/* The line is as tall as the chip: cutting it at the text's own height takes the dots under an Arabic ي. */}
            <bdi className="truncate leading-6">{children}</bdi>
        </span>
    );
}

// What someone is carrying, in the same words on every card that has tasks: the open tasks ("No
// open tasks" when none), the late ones in the danger ink, and the ones due today in the accent.
// Each is a word as well as a colour.
export function CardWorkload({
    open,
    late,
    today = 0,
    showOpen = true,
}: {
    open: number;
    late: number;
    today?: number;
    showOpen?: boolean;
}) {
    const t = useTranslations('common');

    return (
        <>
            {showOpen && (
                <span className={cn(cardFact, 'tabular-nums')}>
                    <ListTodo className={cardFactIcon} aria-hidden={true} />
                    {t('openTasksCount', { count: open })}
                </span>
            )}
            {late > 0 && (
                <span className="inline-flex h-6 shrink-0 items-center gap-1 rounded-full bg-danger/12 px-2.5 text-xs font-medium text-danger tabular-nums">
                    <AlarmClock className={cardFactIcon} aria-hidden={true} />
                    {t('lateTasksCount', { count: late })}
                </span>
            )}
            {today > 0 && (
                <span className="inline-flex h-6 shrink-0 items-center gap-1 rounded-full bg-accent/12 px-2.5 text-xs font-medium text-accent tabular-nums">
                    <CalendarClock className={cardFactIcon} aria-hidden={true} />
                    {t('dueTodayCount', { count: today })}
                </span>
            )}
        </>
    );
}

// How much of the work is done: a short bar and "done/total", green once all of it is. `label`
// says it in words for the hover and for assistive technology.
export function CardProgress({ done, total, label }: { done: number; total: number; label: string }) {
    const count = useCount();

    if (total === 0) {
        return null;
    }

    return (
        <span
            title={label}
            className={cn(
                'inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full bg-text/[0.06] px-2.5 text-xs text-text-muted tabular-nums ring-1 ring-text/[0.06] ring-inset max-sm:h-auto max-sm:gap-1 max-sm:bg-transparent max-sm:px-0 max-sm:ring-0',
                done === total && 'bg-success/12 text-success ring-success/20 max-sm:bg-transparent max-sm:ring-0',
            )}
        >
            <ListChecks className="size-3.5" aria-hidden={true} />
            <progress
                className={cn('h-1 w-8 max-sm:hidden', done === total ? 'text-success' : 'text-accent')}
                value={done}
                max={total}
                aria-label={label}
            />
            <span aria-hidden={true}>{`${count(done)}/${count(total)}`}</span>
            <span className="sr-only">{label}</span>
        </span>
    );
}
