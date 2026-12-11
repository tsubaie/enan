import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

type Props = {
    open: boolean;
    toggle: () => void;
    /** A picture of the next item, not a control: it dissolves into the panel while the rest is folded. */
    peek: ReactNode;
};

// A long part of a record (completed subtasks, comments) shows its first items and folds the rest.
// The next item dissolves under the words "Show more", and the two are one button: a press anywhere
// on it opens the rest, and "Show less" folds them again.
export function FoldMore({ open, toggle, peek }: Props) {
    const t = useTranslations('common');

    return (
        <button
            type="button"
            aria-expanded={open}
            className="press-wash group/more grid min-w-0 rounded-lg text-start outline-none hover:bg-text/5 focus-visible:ring-3 focus-visible:ring-ring/50"
            onClick={toggle}
        >
            {!open && (
                <span aria-hidden={true} className="fold-peek grid min-w-0">
                    {peek}
                </span>
            )}
            <span
                className={cn(
                    'justify-self-center px-3 text-xs text-text-muted group-hover/more:text-text',
                    open ? 'py-2' : '-mt-2.5 pb-1.5',
                )}
            >
                {open ? t('less') : t('more')}
            </span>
        </button>
    );
}
