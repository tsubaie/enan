import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

/** How long a call has lasted, `02:14`, read from the left in Arabic too. */
export function CallClock({ seconds, className }: { seconds: number; className?: string }) {
    const t = useTranslations('assistant');
    const pair = (value: number) => String(value).padStart(2, '0');

    return (
        <span role="timer" aria-label={t('callDuration')} className={cn('inline-flex items-center gap-1.5', className)}>
            <bdi dir="ltr" className="tabular-nums">
                {pair(Math.floor(seconds / 60))}:{pair(Math.floor(seconds) % 60)}
            </bdi>
        </span>
    );
}
