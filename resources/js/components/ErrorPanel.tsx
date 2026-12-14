import type { ReactNode } from 'react';

import { Button } from './Button';

type Props = { children: ReactNode; action?: { label: string; run: () => void } | undefined };

/** Ported from Enan's ErrorPanel: what went wrong, and the one thing to do about it. */
export function ErrorPanel({ children, action }: Props) {
    return (
        <div
            role="alert"
            className="rounded-2xl border border-danger/30 bg-danger-soft p-4 text-sm leading-relaxed wrap-anywhere"
        >
            <p>{children}</p>
            {action && (
                <Button variant="outline" className="mt-3" onClick={action.run}>
                    {action.label}
                </Button>
            )}
        </div>
    );
}
