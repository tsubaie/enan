import { useId, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

export const recordHeading = 'flex items-center gap-2 px-2 text-xs font-semibold text-text-muted';
const recordRule = 'border-t border-border/60 pt-6';

type Props = {
    /** Lets a link open the page at this section. */
    id?: string;
    title: string;
    /** Sits beside the heading, such as a checklist's progress. */
    aside?: ReactNode;
    /** Draws a rule above: the record changes subject here (its facts end, its history begins). */
    ruled?: boolean;
    children: ReactNode;
};

// Every part of a record under its properties opens the same way: one quiet heading, then the part.
export function RecordSection({ id, title, aside, ruled = false, children }: Props) {
    const heading = useId();

    return (
        <section
            id={id}
            aria-labelledby={heading}
            className={cn('grid min-w-0 scroll-mt-6 gap-2', ruled && recordRule)}
        >
            <h3 id={heading} className={recordHeading}>
                {title}
                {aside}
            </h3>
            {children}
        </section>
    );
}
