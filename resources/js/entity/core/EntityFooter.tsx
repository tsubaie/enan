import { RotateCcw, Trash2 } from 'lucide-react';
import type { ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';

type Props = {
    /** What the module knows about the record: ownership, provenance, freshness. */
    children?: ReactNode;
    /** Offered while the record is live. */
    remove?: (() => void) | undefined;
    /** Offered while the record is in the trash. */
    restore?: (() => void) | undefined;
    pending?: boolean;
};

// Ported from Enan's EntityFooter (EP-B37): every record closes the same way, with the module's
// metadata at the start and the one delete control at the end. It rests on the bottom of the panel
// behind a rule, so the delete control is never the next thing under the record's content. Ghost in the danger ink means
// reversible, with Undo behind it. The colour is not held back until hover, because nothing hovers
// on a tablet.
export function EntityFooter({ children, remove, restore, pending = false }: Props) {
    const t = useTranslations('common');

    return (
        <footer className="mt-auto pt-8">
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-border/70 pt-3 text-xs text-text-muted">
                <span className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">{children}</span>
                <span className="flex shrink-0 items-center gap-1">
                    {restore && (
                        <Button variant="outline" size="sm" disabled={pending} onClick={restore}>
                            <RotateCcw aria-hidden={true} />
                            {t('restore')}
                        </Button>
                    )}
                    {remove && (
                        <Button
                            variant="ghost"
                            size="sm"
                            className="text-danger hover:bg-danger-soft hover:text-danger focus-visible:text-danger dark:hover:bg-danger-soft"
                            disabled={pending}
                            onClick={remove}
                        >
                            <Trash2 aria-hidden={true} />
                            {t('delete')}
                        </Button>
                    )}
                </span>
            </div>
        </footer>
    );
}

/** When the record last changed: relative in the footer, exact on hover. */
export function EntityUpdated({ at }: { at: string }) {
    const t = useTranslations('common');
    const format = useFormatter();
    const when = new Date(at);

    return (
        <span title={format.dateTime(when, { dateStyle: 'medium', timeStyle: 'short' })}>
            {t('updated', { date: format.relativeTime(when, new Date()) })}
        </span>
    );
}
