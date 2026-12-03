import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';

/** EP-B04: the address names a record that is deleted, missing or not the reader's to see. */
export function EntityNotFound({ close }: { close: () => void }) {
    const t = useTranslations('common');

    return (
        <div className="grid justify-items-start gap-4 p-6">
            <h2 tabIndex={-1} className="text-base font-normal outline-none">
                {t('notFound')}
            </h2>
            <Button onClick={close}>{t('close')}</Button>
        </div>
    );
}

/** EP-B15: a loading record shows a placeholder title and rows. */
export function EntityDetailSkeleton() {
    const t = useTranslations('common');

    return (
        <div role="status" className="animate-pulse p-4 lg:p-8">
            <span className="sr-only">{t('loading')}</span>
            <div aria-hidden={true} className="grid gap-4">
                <span className="h-6 w-3/4 rounded bg-surface-raised" />
                <div className="grid gap-2">
                    {['a', 'b', 'c'].map((row) => (
                        <div key={row} className="grid grid-cols-[5.5rem_minmax(0,1fr)] items-center gap-3">
                            <span className="h-3 w-14 rounded bg-surface-raised" />
                            <span className="h-9 rounded-lg bg-surface-raised" />
                        </div>
                    ))}
                </div>
                <span className="h-24 rounded-lg bg-surface-raised" />
            </div>
        </div>
    );
}

/** EP-B03: the open record is not among the rows, and the list says so. */
export function EntityOutside() {
    const t = useTranslations('common');

    return (
        <p role="status" className="border-b bg-warning/10 p-3 text-sm">
            {t('outside')}
        </p>
    );
}
