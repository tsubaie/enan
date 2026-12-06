import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

type Props = {
    icon: LucideIcon;
    /** What a record here carries, as small icons around the picture: up to four. */
    around?: LucideIcon[] | undefined;
    /** A short line above the title, such as an error's status code. */
    eyebrow?: string;
    title: string;
    description: string;
    /** `quiet` is for a list a search or a filter emptied: nothing is missing, so nothing is invited. */
    tone?: 'accent' | 'quiet';
    /** The one way forward, as a button. */
    children?: ReactNode;
    className?: string;
};

// What stands where content will be: a picture of the rows to come, with what belongs here in one
// sentence and the one way to put it there, in the middle of the space the content will fill.
export function EmptyState({
    icon,
    around = [],
    eyebrow,
    title,
    description,
    tone = 'accent',
    children,
    className,
}: Props) {
    const accent = tone === 'accent';

    return (
        <div className={cn('grid min-h-[min(70vh,36rem)] place-items-center overflow-hidden px-6 py-12', className)}>
            <div className="grid max-w-md justify-items-center gap-5 text-center">
                <Picture icon={icon} around={around} accent={accent} />
                <div className="relative grid gap-1.5">
                    {eyebrow && <p className="text-sm font-medium text-text-muted tabular-nums">{eyebrow}</p>}
                    {/* Focusable from code: a record's panel moves focus to its heading. */}
                    <h2
                        tabIndex={-1}
                        className="font-display text-2xl leading-tight font-medium text-balance text-text/85 outline-none"
                    >
                        {title}
                    </h2>
                    <p className="text-sm leading-relaxed text-pretty text-text-muted/80 empty:hidden">{description}</p>
                </div>
                <div className="relative flex flex-wrap justify-center gap-2 empty:hidden">{children}</div>
            </div>
        </div>
    );
}

const spots = [
    'start-0 top-3',
    'end-3 top-0 size-7 opacity-70',
    'start-5 bottom-0 size-7 opacity-70',
    'end-0 bottom-4',
];

// Three rows of the list that is not there yet, the middle one lit, inside rings that fade outwards.
// The frame is as tall as the outer ring, so the text sits below the rings and not inside them.
// The rings pass outside the rows: the rows are glass, and a ring behind one would show through it.
function Picture({ icon: Icon, around, accent }: { icon: LucideIcon; around: LucideIcon[]; accent: boolean }) {
    return (
        <div aria-hidden={true} className="grid h-[19rem] place-items-center">
            <div className="relative grid h-48 w-80 max-w-full place-items-center">
                <div className="absolute top-1/2 left-1/2 grid size-[26rem] -translate-1/2 place-items-center [mask-image:radial-gradient(closest-side,black_50%,transparent)]">
                    {['size-64', 'size-[19rem]'].map((size) => (
                        <span key={size} className={cn('absolute rounded-full border border-text/15', size)} />
                    ))}
                </div>
                <div className="relative grid w-56 gap-2">
                    <Row className="mx-4 opacity-60" />
                    <Row
                        className={cn(
                            'bg-surface-raised shadow-lg',
                            accent ? 'border-accent/60 ring-4 ring-accent/10' : 'border-text/25',
                        )}
                    >
                        <span
                            className={cn(
                                'inline-flex size-8 shrink-0 items-center justify-center rounded-full',
                                accent ? 'bg-accent-soft text-accent' : 'bg-text/10 text-text-muted',
                            )}
                        >
                            <Icon className="size-4" />
                        </span>
                    </Row>
                    <Row className="mx-4 opacity-60" />
                </div>
                {around.slice(0, spots.length).map((Around, index) => (
                    <span
                        key={spots[index]}
                        className={cn(
                            'absolute inline-flex size-8 items-center justify-center rounded-lg border bg-surface-raised/70 text-text-muted',
                            spots[index],
                        )}
                    >
                        <Around className="size-4" />
                    </span>
                ))}
            </div>
        </div>
    );
}

function Row({ className, children }: { className?: string; children?: ReactNode }) {
    return (
        <div className={cn('flex items-center gap-3 rounded-xl border bg-surface-raised/40 px-3 py-2.5', className)}>
            {children ?? <span className="size-6 shrink-0 rounded-full bg-text/10" />}
            <span className="grid flex-1 gap-1.5">
                <span className="h-1.5 w-3/4 rounded-full bg-text/15" />
                <span className="h-1.5 w-1/2 rounded-full bg-text/10" />
            </span>
        </div>
    );
}
