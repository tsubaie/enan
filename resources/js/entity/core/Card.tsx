import { AlarmClock, CalendarClock, ListChecks, ListTodo } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { useCount } from '@/lib/format';
import { cn } from '@/lib/cn';

// Ported from Enan's Card: every list card shares one balanced, uniform-height two-zone layout:
// the title (and an optional quiet inline subtitle) at the start, and structured metadata pills at
// the trailing end so columns scan evenly down the list. The card is one button, so nothing in its
// body is a control of its own (EP-B20).
export function CardRow({ children }: { children: ReactNode }) {
    return (
        <span className="flex min-w-0 flex-1 items-center justify-between gap-4 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            {children}
        </span>
    );
}

export function CardBody({ children }: { children: ReactNode }) {
    return <span className="flex min-w-0 flex-1 items-baseline gap-2.5 overflow-hidden">{children}</span>;
}

export function CardTrail({ children }: { children: ReactNode }) {
    return (
        <span className="flex shrink-0 items-center justify-end gap-2 empty:hidden max-sm:w-full max-sm:flex-wrap max-sm:justify-start max-sm:gap-x-3 max-sm:gap-y-1">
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
        <span className="flex min-w-0 shrink items-center gap-2">
            <span
                dir="auto"
                data-card-title={true}
                className={cn(
                    'plaintext min-w-0 truncate text-sm leading-snug font-medium text-text max-sm:line-clamp-2 max-sm:text-[15px] max-sm:whitespace-normal',
                    done && 'text-text-muted line-through',
                )}
            >
                {children}
            </span>
            {after}
        </span>
    );
}

export function CardExcerpt({ children }: { children: ReactNode }) {
    return (
        <span
            dir="auto"
            data-card-excerpt={true}
            className="plaintext hidden min-w-0 truncate text-xs font-normal text-text-muted/70 md:inline"
        >
            {children}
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
