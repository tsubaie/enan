import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

// Grey shapes in the layout that is about to appear, so a loading page or panel never looks empty
// or frozen. A screen reader hears the label once; the shapes themselves are hidden from it. The
// pulse stops under reduced motion (EP-B15).
export function Skeleton({ label, className, children }: { label: string; className?: string; children: ReactNode }) {
    return (
        <div role="status" className="w-full motion-safe:animate-pulse">
            <span className="sr-only">{label}</span>
            <div aria-hidden={true} className={className}>
                {children}
            </div>
        </div>
    );
}

/** One grey bar; its size comes from the caller. */
export function Bar({ className }: { className?: string }) {
    return <span className={cn('block rounded bg-surface-raised', className)} />;
}

/** Rows of a list: a mark at the start, a title over a quieter line. */
export function SkeletonRows({ count, mark = false }: { count: number; mark?: boolean }) {
    return (
        <div className="grid gap-0.5">
            {Array.from({ length: count }, (_, row) => (
                <div key={row} className="flex items-start gap-3 rounded-xl px-2.5 py-2.5">
                    {mark && <span className="size-8 shrink-0 rounded-full bg-surface-raised" />}
                    <div className="grid min-w-0 flex-1 gap-2 pt-1">
                        <Bar className={cn('h-3.5', row % 2 ? 'w-3/5' : 'w-4/5')} />
                        <Bar className="h-3 w-1/4" />
                    </div>
                </div>
            ))}
        </div>
    );
}
