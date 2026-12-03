import { ChevronDown } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Button } from './Button';

type Props = {
    shown: number;
    /** How many there are in all, when that is known. */
    total?: number | undefined;
    pending: boolean;
    onMore: () => void;
};

// Ported from Enan's ShowMore (EP-B47): every long list shows more the same way, a button the
// reader presses, never rows that arrive by themselves while scrolling. Beside it, one status line
// says how many are shown, of how many when that is known.
export function ShowMore({ shown, total, pending, onMore }: Props) {
    const t = useTranslations('common');

    return (
        <div className="grid justify-items-center gap-1 pb-4">
            <Button variant="ghost" className="mt-3 min-h-11" disabled={pending} onClick={onMore}>
                {t('more')}
                {/* The words carry the meaning; the chevron says the rest appears here, below. */}
                <ChevronDown aria-hidden={true} />
            </Button>
            <p role="status" className="text-xs font-light text-text-muted">
                {total === undefined ? t('showingCount', { shown }) : t('showing', { shown, total })}
            </p>
        </div>
    );
}
