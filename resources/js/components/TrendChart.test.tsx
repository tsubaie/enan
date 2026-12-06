import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { Gauge, MeterArc } from './Meter';
import { TrendChart } from './TrendChart';

afterEach(cleanup);

const labels = { period: 'Period', value: 'Reading', target: 'Target', caption: 'Readings and targets for Revenue' };

describe('TrendChart', () => {
    it('KPIS-B05: every figure drawn is also in a table, with the target column only when one is set', () => {
        const { container } = render(
            <TrendChart
                series={[
                    { key: '1', label: 'Q1 2026', value: 40, target: 50 },
                    { key: '2', label: 'Q2 2026', value: null, target: 60 },
                    { key: '3', label: 'Q3 2026', value: 70, target: null },
                ]}
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );

        expect(screen.getByRole('table', { name: labels.caption })).toBeTruthy();
        expect(screen.getAllByRole('row')).toHaveLength(4);
        expect(screen.getByRole('cell', { name: '70%' })).toBeTruthy();
        // Two bars, two target dots joined by one line.
        expect(container.querySelectorAll('svg[viewBox] rect')).toHaveLength(2);
        expect(container.querySelectorAll('circle.stroke-surface')).toHaveLength(2);
        expect(container.querySelectorAll('polyline')).toHaveLength(1);
    });

    it('KPIS-B05: a negative reading is a bar as long as its size', () => {
        const { container } = render(
            <TrendChart
                series={[{ key: '1', label: 'Q1 2026', value: -40, target: null }]}
                labels={labels}
                format={String}
            />,
        );

        expect(Number(container.querySelector('svg[viewBox] rect')?.getAttribute('height'))).toBeGreaterThan(0);
    });

    it('KPIS-B05: a reading is written inside its bar at the foot, or on top of a bar too short for it', () => {
        const { container } = render(
            <TrendChart
                series={[
                    { key: '1', label: 'Q1 2026', value: 40, target: null },
                    { key: '2', label: 'Q2 2026', value: 1, target: null },
                ]}
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );
        const figure = (text: string) =>
            [...container.querySelectorAll('svg[viewBox] text')].find((node) => node.textContent === text);

        // The floor is at 214: the first sits just above it, the second above its own short bar.
        expect(figure('40%')?.getAttribute('y')).toBe('206');
        expect(figure('40%')?.getAttribute('class')).toContain('fill-on-accent');
        expect(Number(figure('1%')?.getAttribute('y'))).toBeLessThan(206);
        expect(figure('1%')?.getAttribute('class')).toContain('fill-text-muted');
    });

    it('leaves the target out when no period has one', () => {
        render(
            <TrendChart
                series={[{ key: '1', label: 'Q1 2026', value: 40, target: null }]}
                labels={labels}
                format={String}
            />,
        );

        expect(screen.queryByRole('columnheader', { name: 'Target' })).toBeNull();
    });
});

describe('Meter', () => {
    it('KPIS-B03: an arc is drawn only when there is a proportion, and never past full', () => {
        const { container, rerender } = render(<MeterArc ratio={null} tone="neutral" />);

        expect(container.querySelector('.meter-arc')).toBeNull();

        rerender(<MeterArc ratio={3.2} tone="positive" />);

        const track = container.querySelector('path.stroke-border')?.getAttribute('d');

        expect(container.querySelector('.meter-arc')?.getAttribute('d')).toBe(track);
    });

    it('KPIS-B03: the gauge says in words what it draws', () => {
        render(
            <Gauge achievement={0.5} tone="caution" label="50% of target · Partially achieved">
                50%
            </Gauge>,
        );

        expect(screen.getByRole('img', { name: '50% of target · Partially achieved' })).toBeTruthy();
    });
});
