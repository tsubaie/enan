import { Check, LoaderCircle, TriangleAlert } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

type Props = { state: 'idle' | 'saving' | 'saved' | 'error' | 'conflict'; className?: string };

// Ported from Enan's SaveStatus (EP-B10): one way to say "your change is safe". A spinner while
// saving, a tick for two seconds after, a warning that stays until retried. It is a live region.
export function SaveStatus({ state, className }: Props) {
    const t = useTranslations('common');
    const failed = state === 'error' || state === 'conflict';

    return (
        <span
            role="status"
            className={cn(
                'inline-flex min-h-6 items-center gap-1.5 rounded-full px-2 text-xs font-medium transition-colors',
                state === 'saving' && 'bg-surface-raised text-text-muted',
                state === 'saved' && 'bg-accent-soft text-accent',
                failed && 'bg-danger-soft text-danger',
                className,
            )}
        >
            {state === 'saving' && (
                <LoaderCircle className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden={true} />
            )}
            {state === 'saved' && <Check className="save-tick size-3.5" aria-hidden={true} />}
            {failed && <TriangleAlert className="size-3.5" aria-hidden={true} />}
            {state === 'saving' && t('saving')}
            {state === 'saved' && t('saved')}
            {failed && t('saveFailed')}
        </span>
    );
}
