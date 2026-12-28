import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { KpiCard } from './KpiCard';
import { swapWith } from './KpiMove';
import type { Kpi } from './types';

afterEach(cleanup);

const kpi: Kpi = {
    id: 'a',
    revision: 1,
    name: 'Revenue',
    unit: 'sar',
    direction: 'lower',
    frequency: 'quarterly',
    category: null,
    objective_id: 'growth',
    objective_name: 'Growth',
    objective_deleted: false,
    owner: null,
    sort_order: 0,
    reminders_enabled: true,
    updated_at: '2026-08-10T00:00:00Z',
    deleted_at: null,
    deleted_op_id: null,
    meta: {
        current: 90,
        current_date: '2026-08-01',
        value: 90,
        percent_change: 0.2,
        effective_target: 100,
        effective_target_period: { year: 2026, period: 3 },
        status: 'near_target',
        achievement: 0.9,
    },
};

describe('KpiCard', () => {
    it('KPIS-B07, KPIS-B28: a tile says the status in words, the figure and its target with their unit, and the move', () => {
        const { container } = renderWithMessages(<KpiCard kpi={kpi} today="2026-08-10" />);

        expect(screen.getByText('Revenue')).toBeTruthy();
        expect(screen.getByText('Partially achieved')).toBeTruthy();
        expect(screen.getByText('Lower is better')).toBeTruthy();
        expect(screen.getByText('90 SAR')).toBeTruthy();
        expect(screen.getByText('90%')).toBeTruthy();
        expect(screen.getByText('Target 100 SAR · Q3 2026')).toBeTruthy();
        // KPIS-B04: on a KPI where lower is better, a rise is bad news whatever its sign.
        expect(screen.getByText('+20%').className).toContain('text-status-bad-ink');
        expect(container.querySelector('[data-kpi-tone="caution"]')).toBeTruthy();
        expect(container.querySelector('.meter-arc')).toBeTruthy();
    });

    it('KPIS-B31: with nothing read this period the tile says so, and names the last reading as that', () => {
        const stale: Kpi = {
            ...kpi,
            meta: {
                ...kpi.meta,
                value: null,
                achievement: null,
                percent_change: null,
                status: 'stale',
                effective_target: null,
                effective_target_period: null,
            },
        };
        const { container } = renderWithMessages(<KpiCard kpi={stale} today="2026-08-10" />);

        expect(screen.getByText('Stale')).toBeTruthy();
        expect(screen.getAllByText('N/A')).toHaveLength(2);
        expect(screen.getByText('Last reading 90 SAR · 9 days ago')).toBeTruthy();
        expect(screen.getByText('No target')).toBeTruthy();
        // No proportion to draw: the arc stays an empty track.
        expect(container.querySelector('.meter-arc')).toBeNull();

        // A reading taken today is not "in 0 days".
        cleanup();
        renderWithMessages(<KpiCard kpi={stale} today={stale.meta.current_date ?? ''} />);

        expect(screen.getByText('Last reading 90 SAR · today')).toBeTruthy();
    });

    it('KPIS-B27: a tile changes places only with its neighbour under the same objective', () => {
        const items = [kpi, { ...kpi, id: 'b' }, { ...kpi, id: 'c', objective_id: null }];

        expect(swapWith(items[0] as Kpi, items, 1)).toEqual(['b', 'a']);
        expect(swapWith(items[1] as Kpi, items, -1)).toEqual(['b', 'a']);
        expect(swapWith(items[0] as Kpi, items, -1)).toBeNull();
        expect(swapWith(items[1] as Kpi, items, 1)).toBeNull();
        expect(swapWith(items[2] as Kpi, items, -1)).toBeNull();
    });
});
