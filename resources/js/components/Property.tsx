import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

type Props = {
    label: string;
    icon?: LucideIcon;
    children: ReactNode;
    /** The row is being read: the control drops its chrome until the pointer or keyboard arrives. */
    quiet?: boolean;
    /** Nobody has set this value, so it is muted. */
    empty?: boolean;
    /** In a strip, the value needs the room of two facts (a capsule of long choices). */
    wide?: boolean;
};

// A checkbox is a span with a hidden input behind it: named here so a press on it is not sent on to that input.
const controls = '[role="checkbox"], button, input, textarea, select, a[href]';

// Ported from Enan's Property (EP-B25): a record is a record before it is a form. A property reads
// label, then value, on one line; the control keeps its own accessible label.
export function Property({ icon: Icon, label, children, quiet = false, empty = false, wide = false }: Props) {
    return (
        // The label is part of the target: a press beside the control is a press on it. It is a
        // pointer shortcut only; the control stays the one stop for the keyboard and for names.
        <div
            onClick={(event) => {
                const control = event.currentTarget.querySelector<HTMLElement>(controls);
                // A control's popup is drawn elsewhere on the page but still reports here: a choice made in
                // it is not a press on the property, and answering it would open the popup again.
                const here = event.currentTarget.contains(event.target as Node);

                if (control && here && !(event.target as Element).closest(controls)) {
                    control.focus();
                    control.click();
                }
            }}
            className={cn(
                'property grid min-h-11 grid-cols-[6.5rem_minmax(0,1fr)] items-center gap-3 px-3 py-1 text-sm',
                quiet && 'property-quiet',
                empty && 'property-empty',
                wide && 'property-wide',
            )}
        >
            <span className="flex min-w-0 items-center gap-1.5 text-meta text-text-muted">
                {Icon && <Icon aria-hidden className="size-4 shrink-0" />}
                {label}
            </span>
            {children}
        </div>
    );
}

type SheetProps = {
    children: ReactNode;
    /** Kept for callers; every sheet renders as the unified label-value rows (EP-B52). */
    layout?: 'rows' | 'strip';
    className?: string;
};

/** ADR 0030 / EP-B52: a record's properties sit together in one shared row sheet. */
export function PropertySheet({ children, className }: SheetProps) {
    return (
        <div
            className={cn(
                'property-sheet property-rows grid min-w-0 gap-0.5 border-y border-border/70 py-2',
                className,
            )}
        >
            {children}
        </div>
    );
}
