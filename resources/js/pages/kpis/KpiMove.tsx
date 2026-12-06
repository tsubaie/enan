import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { useNotice } from '@/components/Toast';
import { useAction } from '@/entity/adapter/useAction';

import type { Kpi } from './types';

const button =
    'flex size-7 items-center justify-center rounded-full text-text-muted hover:bg-surface-raised hover:text-text disabled:pointer-events-none disabled:opacity-30';

/** KPIS-B27: the two KPIs that change places, in their new order. A tile only moves within its objective. */
export function swapWith(kpi: Kpi, items: Kpi[], by: -1 | 1): string[] | null {
    const group = items.filter((other) => other.objective_id === kpi.objective_id);
    const other = group[group.findIndex((row) => row.id === kpi.id) + by];

    return other ? (by < 0 ? [kpi.id, other.id] : [other.id, kpi.id]) : null;
}

// Ported from Enan's EntityRowGrip (EP-B46): a tile's two move buttons, one place earlier and one
// later, in its end corner beside the button that opens it. The arrows point the way the tile will
// go and mirror in Arabic. They show under the pointer or with focus, and always on touch.
export function KpiMove({ kpi, items }: { kpi: Kpi; items: Kpi[] }) {
    const t = useTranslations('common');
    const act = useAction('kpis');
    const notice = useNotice();
    const [saving, setSaving] = useState(false);
    const move = (ids: string[] | null) => {
        if (!ids) {
            return;
        }

        setSaving(true);
        act('put', '/kpis/order', { ids })
            .then(
                () => notice(t('orderSaved')),
                () => notice(t('orderNotSaved')),
            )
            .finally(() => setSaving(false));
    };

    return (
        <span className="row-move absolute end-2 bottom-2 z-10 hidden items-center gap-0.5 rounded-full bg-surface-raised/60 p-0.5 opacity-0 transition-opacity group-hover/row:opacity-100 focus-within:opacity-100 sm:flex sm:pointer-coarse:opacity-100">
            <button
                type="button"
                aria-label={t('moveEarlier', { name: kpi.name })}
                disabled={saving || !swapWith(kpi, items, -1)}
                className={button}
                onClick={() => move(swapWith(kpi, items, -1))}
            >
                <ChevronLeft className="size-4 rtl:-scale-x-100" aria-hidden={true} />
            </button>
            <button
                type="button"
                aria-label={t('moveLater', { name: kpi.name })}
                disabled={saving || !swapWith(kpi, items, 1)}
                className={button}
                onClick={() => move(swapWith(kpi, items, 1))}
            >
                <ChevronRight className="size-4 rtl:-scale-x-100" aria-hidden={true} />
            </button>
        </span>
    );
}
