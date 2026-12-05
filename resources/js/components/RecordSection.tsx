import { useId, type ReactNode } from 'react';

type Props = {
    title: string;
    /** Sits beside the heading, such as a checklist's progress. */
    aside?: ReactNode;
    children: ReactNode;
};

// Every part of a record under its properties opens the same way: one quiet heading, then the part.
export function RecordSection({ title, aside, children }: Props) {
    const heading = useId();

    return (
        <section aria-labelledby={heading} className="grid min-w-0 gap-2">
            <h3 id={heading} className="flex items-center gap-2 px-2 text-xs font-medium text-text-muted">
                {title}
                {aside}
            </h3>
            {children}
        </section>
    );
}
