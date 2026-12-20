import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

const tones = {
    danger: 'bg-danger/15 text-danger',
    positive: 'bg-status-good/15 text-status-good-ink',
    caution: 'bg-status-warn/15 text-status-warn-ink',
};

export type CountTone = keyof typeof tones;

// Ported from Enan's CountCircle: one or two digits sit in a 20 px disc, more stretch it into a
// capsule. `current` gives it the accent, as the selected row of a navigation list has.
export function CountCircle({
    children,
    current,
    tone,
    className,
}: {
    children: ReactNode;
    current?: boolean;
    tone?: CountTone;
    className?: string;
}) {
    return (
        <span
            className={cn(
                'count-tick inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 text-xs leading-none font-normal tabular-nums [text-box:trim-both_cap_alphabetic]',
                tone
                    ? tones[tone]
                    : current
                      ? 'bg-accent-soft text-accent'
                      : 'bg-[var(--nav-selected)] text-text-muted',
                className,
            )}
        >
            {children}
        </span>
    );
}
