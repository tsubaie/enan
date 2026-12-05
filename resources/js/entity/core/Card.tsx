import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's Card: the pieces every list card is built from, so a task, a note and a person
// read as one family. A card reads top to bottom: the title, at most one light line under it, then
// the facts that decide what to do with the item. The card is one button, so nothing in its body is
// a control of its own (EP-B20).
export function CardBody({ children }: { children: ReactNode }) {
    return <span className="flex min-w-0 flex-1 flex-col gap-1.5">{children}</span>;
}

/** `after` sits beside the title on its line (a task's priority); `done` strikes it through. */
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
        <span className="flex min-w-0 items-center gap-2.5">
            <span
                dir="auto"
                data-card-title={true}
                className={cn(
                    'plaintext line-clamp-2 min-w-0 text-nav leading-snug font-normal whitespace-normal',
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
            className="plaintext line-clamp-1 max-w-full min-w-0 self-start text-sm font-extralight whitespace-normal text-text-muted"
        >
            {children}
        </span>
    );
}

export function CardFacts({ children }: { children: ReactNode }) {
    return (
        <span
            data-card-facts={true}
            className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-1 text-xs font-light text-text-muted empty:hidden"
        >
            {children}
        </span>
    );
}

export const cardFact = 'inline-flex min-w-0 items-center gap-1.5';
export const cardFactIcon = 'size-3.5 shrink-0';

/** A short label at the card's end: what kind of thing this is, or a tag it carries. */
export function Chip({ children }: { children: ReactNode }) {
    return (
        <span className="inline-flex h-6 max-w-32 shrink-0 items-center rounded-full bg-text/8 px-2.5 text-xs text-text-muted">
            {/* The line is as tall as the chip: cutting it at the text's own height takes the dots under an Arabic ي. */}
            <bdi className="truncate leading-6">{children}</bdi>
        </span>
    );
}
