import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { useCount } from '@/lib/format';

import type { BulkAction, Entity } from './types';

type Props<T extends Entity> = { items: T[]; actions: BulkAction<T>[]; clear: () => void };

// Ported from Enan's EntityBulkBar: how many rows are selected and what can be done to them. It
// rises in under the toolbar when the first row is selected (EP-B24).
export function EntityBulkBar<T extends Entity>({ items, actions, clear }: Props<T>) {
    const t = useTranslations('common');
    const count = useCount();
    const [active, setActive] = useState<BulkAction<T> | null>(null);
    const [failed, setFailed] = useState(false);

    const finish = (cleared: boolean, failure = false) => {
        setActive(null);
        setFailed(failure);

        if (cleared) {
            clear();
        }
    };

    const run = (action: BulkAction<T>) => {
        void action.run?.(items).then(
            () => finish(true),
            () => finish(false, true),
        );
    };

    return (
        <div data-entity-bulk={true} className="rise-in grid basis-full gap-2 border-t pt-3 text-xs text-text-muted">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <span aria-live="polite">{t('selectedCount', { count: count(items.length) })}</span>
                <div className="flex flex-wrap gap-1">
                    {actions.map((action) => (
                        <Button
                            key={action.id}
                            size="sm"
                            variant="outline"
                            disabled={items.length === 0 || action.enabled?.(items) === false}
                            onClick={() => (action.confirm || action.render ? setActive(action) : run(action))}
                        >
                            {action.label}
                        </Button>
                    ))}
                    <Button size="sm" variant="ghost" onClick={clear}>
                        {t('doneSelecting')}
                    </Button>
                </div>
            </div>
            {failed && <ErrorPanel>{t('error')}</ErrorPanel>}
            {active?.render?.(items, finish)}
            {active?.confirm && !active.render && (
                // EP-B21: the one small dialog a bulk action asks its question in.
                <Dialog open={true} onOpenChange={(open) => !open && finish(false)}>
                    <DialogContent closeLabel={t('close')}>
                        <DialogTitle>{active.confirm.title}</DialogTitle>
                        <DialogDescription>{active.confirm.description}</DialogDescription>
                        <DialogFooter>
                            <Button variant="outline" onClick={() => finish(false)}>
                                {t('cancel')}
                            </Button>
                            <Button onClick={() => run(active)}>{t('confirm')}</Button>
                        </DialogFooter>
                    </DialogContent>
                </Dialog>
            )}
        </div>
    );
}
