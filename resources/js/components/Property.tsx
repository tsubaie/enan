import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

type Props = {
    label: string;
    children: ReactNode;
    /** The row is being read: the control drops its chrome until the pointer or keyboard arrives. */
    quiet?: boolean;
    /** Nobody has set this value, so it is muted. */
    empty?: boolean;
};

// Ported from Enan's Property (EP-B25): a record is a record before it is a form. A property reads
// label, then value, on one line; the control keeps its own accessible label.
export function Property({ label, children, quiet = false, empty = false }: Props) {
    return (
        <div
            className={cn(
                'property grid min-h-11 grid-cols-[6.5rem_minmax(0,1fr)] items-center gap-3 px-3 py-1 text-sm',
                quiet && 'property-quiet',
                empty && 'property-empty',
            )}
        >
            <span className="text-meta text-text-muted">{label}</span>
            {children}
        </div>
    );
}

/** ADR 0030: a record's properties sit together on one inset sheet with quiet dividers. */
export function PropertySheet({ children }: { children: ReactNode }) {
    return (
        <div className="property-sheet grid divide-y divide-border/70 overflow-hidden rounded-xl border bg-bg/50 py-0.5">
            {children}
        </div>
    );
}
