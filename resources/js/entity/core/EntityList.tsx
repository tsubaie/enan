import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { cn } from '@/lib/cn';

import type { Entity } from './types';

type Props<T extends Entity> = {
    items: T[];
    /** The open record's id, so its row reads as current. */
    current: string | null;
    row: (item: T) => ReactNode;
    /** A row's leading control, outside the button that opens it (EP-B20). */
    lead?: (item: T) => ReactNode;
    open: (id: string) => void;
    create: () => void;
};

// EP-B20: a card row is an inset sheet with a 56 px minimum target, and it is one button. The
// button paints nothing of its own on hover, so the whole card changes as one surface.
const card =
    'entity-card entity-glass mx-3 mb-2 overflow-hidden rounded-2xl border bg-bg/50 hover:border-accent/40 hover:bg-surface-raised/60 @lg:mx-0 @lg:me-6';
const opener =
    'entity-card-open h-auto min-h-14 min-w-0 flex-1 justify-start rounded-none px-3 py-3.5 text-start whitespace-normal hover:bg-transparent active:bg-transparent';

export function EntityList<T extends Entity>({ items, current, row, lead, open, create }: Props<T>) {
    const t = useTranslations('common');

    if (items.length === 0) {
        return (
            <div className="grid justify-items-start gap-3 px-4 py-10 min-[32rem]:ps-0">
                <p className="text-nav">{t('empty')}</p>
                <p className="text-sm text-text-muted">{t('emptyDescription')}</p>
                <Button onClick={create}>{t('create')}</Button>
            </div>
        );
    }

    return (
        <ul className="min-w-0 pt-1">
            {items.map((item) => (
                <li key={item.id} className="min-w-0">
                    <div
                        className={cn(
                            'entity-row group/row relative flex min-w-0 items-center transition-colors',
                            card,
                        )}
                        data-current={current === item.id ? '' : undefined}
                    >
                        {lead && <div className="ms-3 flex shrink-0 items-center">{lead(item)}</div>}
                        <Button
                            variant="ghost"
                            data-row-id={item.id}
                            aria-current={current === item.id ? 'true' : undefined}
                            className={opener}
                            onClick={() => open(item.id)}
                        >
                            {row(item)}
                        </Button>
                    </div>
                </li>
            ))}
        </ul>
    );
}
