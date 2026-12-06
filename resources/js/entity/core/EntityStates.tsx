import { FileSearch } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { EmptyState } from '@/components/EmptyState';
import { ErrorPanel } from '@/components/ErrorPanel';

/** EP-B04: the address names a record that is deleted, missing or not the reader's to see. */
export function EntityNotFound({ close }: { close: () => void }) {
    const t = useTranslations('common');

    return (
        <EmptyState icon={FileSearch} tone="quiet" title={t('notFoundTitle')} description={t('notFound')}>
            <Button onClick={close}>{t('close')}</Button>
        </EmptyState>
    );
}

/** EP-B16: the record did not arrive. The panel says so and offers to ask again. */
export function EntityLoadFailed({ retry, close }: { retry: () => void; close: () => void }) {
    const t = useTranslations('common');

    return (
        <div className="grid justify-items-start gap-4 p-6">
            <h2 tabIndex={-1} className="sr-only">
                {t('error')}
            </h2>
            <div className="w-full">
                <ErrorPanel action={{ label: t('retry'), run: retry }}>{t('error')}</ErrorPanel>
            </div>
            <Button variant="ghost" onClick={close}>
                {t('close')}
            </Button>
        </div>
    );
}

/** EP-B15: a loading record shows a placeholder title and rows. */
export function EntityDetailSkeleton() {
    const t = useTranslations('common');

    return (
        <div role="status" className="motion-safe:animate-pulse p-4 lg:p-8">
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

/** EP-B15: a list that is being fetched shows six placeholder rows. */
export function EntityListSkeleton() {
    const t = useTranslations('common');

    return (
        <div role="status" className="motion-safe:animate-pulse pt-1">
            <span className="sr-only">{t('loading')}</span>
            <div aria-hidden={true}>
                {['a', 'b', 'c', 'd', 'e', 'f'].map((row) => (
                    <div
                        key={row}
                        className="mx-3 mb-2 grid min-h-14 content-center gap-2 rounded-2xl border px-3 py-3.5 @lg:mx-0 @lg:me-6"
                    >
                        <span className="h-3.5 w-2/5 rounded bg-surface-raised" />
                        <span className="h-3 w-1/4 rounded bg-surface-raised" />
                    </div>
                ))}
            </div>
        </div>
    );
}

/** EP-B03: the open record is not among the rows, and the list says so and offers the way to it. */
export function EntityOutside({ showAll }: { showAll: () => void }) {
    const t = useTranslations('common');

    return (
        <p role="status" className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b bg-warning/10 p-3 text-sm">
            {t('outside')}
            <Button variant="outline" size="sm" onClick={showAll}>
                {t('showAll')}
            </Button>
        </p>
    );
}
