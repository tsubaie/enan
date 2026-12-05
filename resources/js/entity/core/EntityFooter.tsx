import { RotateCcw } from 'lucide-react';
import type { ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';

type Props = {
    /** What the module knows about the record: ownership, provenance, freshness. */
    children?: ReactNode;
    /** Offered while the record is in the trash. */
    restore?: (() => void) | undefined;
    pending?: boolean;
};

// Ported from Enan's EntityFooter (EP-B37): every record closes the same way, with the module's
// metadata, resting on the bottom of the panel behind a rule. A record in the trash is offered
// Restore here, where the eye lands; moving a live record to the trash is in the bar's menu, so
// nothing red waits under a record that is only being read.
export function EntityFooter({ children, restore, pending = false }: Props) {
    const t = useTranslations('common');

    return (
        <footer className="mt-auto pt-8">
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-border/60 pt-3 text-xs text-text-muted">
                <span className="flex min-w-0 flex-1 flex-wrap items-center justify-between gap-x-3 gap-y-1">
                    {children}
                </span>
                {restore && (
                    <Button variant="outline" size="sm" disabled={pending} onClick={restore}>
                        <RotateCcw aria-hidden={true} />
                        {t('restore')}
                    </Button>
                )}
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
