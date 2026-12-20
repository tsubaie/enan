import { cleanup, fireEvent, render, screen } from '@testing-library/react';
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
        const figure = (text: string) =>
            [...container.querySelectorAll('svg[viewBox] text')].find((node) => node.textContent === text);

        // Two bars, and a tick for each of the two targets with its figure at the tick's left end.
        expect(container.querySelectorAll('svg[viewBox] path[data-bar]')).toHaveLength(2);
        expect(container.querySelectorAll('line[data-target]')).toHaveLength(2);
        expect(figure('50%')?.getAttribute('text-anchor')).toBe('end');
        expect(figure('60%')?.getAttribute('text-anchor')).toBe('end');
    });

    it('KPIS-B05: a negative reading is a bar as long as its size', () => {
        const { container } = render(
            <TrendChart
                series={[{ key: '1', label: 'Q1 2026', value: -40, target: null }]}
                labels={labels}
                format={String}
            />,
        );

        expect(container.querySelector('svg[viewBox] path[data-bar]')?.getAttribute('d')).toBeTruthy();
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

        // The floor is at 162: the first sits just above it, the second above its own short bar.
        expect(figure('40%')?.getAttribute('y')).toBe('153');
        expect(figure('40%')?.getAttribute('class')).toContain('fill-current');
        expect(Number(figure('1%')?.getAttribute('y'))).toBeLessThan(153);
        expect(figure('1%')?.getAttribute('class')).toContain('font-semibold');
    });

    it('KPIS-B05: bars keep their solid performance colors on hover, and a long target stands over its tick', () => {
        const { container } = render(
            <TrendChart
                series={[
                    { key: '1', label: 'Q1 2026', value: 4_000_000, target: 5_000_000, tone: 'negative' },
                    { key: '2', label: 'Q2 2026', value: 5_500_000, target: 6_000_000, tone: 'caution' },
                ]}
                labels={labels}
                format={(value) => `${value} SAR a quarter`}
            />,
        );
        const bars = [...container.querySelectorAll('svg[viewBox] path[data-bar]')];
        fireEvent.mouseEnter(bars[0]!);
        expect(screen.getByText('4000000 SAR a quarter', { selector: 'strong' })).toBeTruthy();
        const targets = [...container.querySelectorAll('svg[viewBox] text')].filter(
            (node) => node.textContent === '5000000 SAR a quarter' || node.textContent === '6000000 SAR a quarter',
        );

        expect(bars.map((bar) => bar.getAttribute('class'))).toEqual(['fill-chart-bad', 'fill-chart-warn']);
        expect(bars.map((bar) => bar.parentElement?.getAttribute('class'))).toEqual(['text-white', 'text-black']);
        expect(container.querySelector('g.opacity-40')).toBeNull();
        expect(targets.map((node) => node.getAttribute('text-anchor'))).toEqual(['middle', 'middle']);
    });

    it('KPIS-B05: each period keeps its own discrete target tick, while compact labels fit inside bars', () => {
        const { container } = render(
            <TrendChart
                series={[
                    { key: '1', label: 'Q1 2026', value: 4_200_000, target: 5_000_000 },
                    { key: '2', label: 'Q2 2026', value: 5_350_000, target: 5_000_000 },
                ]}
                labels={labels}
                format={(value) => `${value.toLocaleString('en')} SAR`}
                formatCompact={(value) => `${value / 1_000_000}M`}
            />,
        );

        expect(container.querySelectorAll('line[data-target]')).toHaveLength(2);
        expect(screen.getByRole('cell', { name: '5,350,000 SAR' })).toBeTruthy();
        const svgTexts = [...container.querySelectorAll('svg[viewBox] text')].map((node) => node.textContent);

        expect(svgTexts).toContain('4.2M');
        expect(svgTexts).toContain('5.35M');
        expect(svgTexts.filter((text) => text === '5M')).toHaveLength(2);
    });

    it('KPIS-B05: places earliest period on the right and latest on the left in RTL', () => {
        const { container } = render(
            <TrendChart
                series={[
                    { key: '1', label: 'Q1 2026', value: 40, target: 50 },
                    { key: '2', label: 'Q4 2026', value: 70, target: 80 },
                ]}
                rtl={true}
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );
        const xOf = (text: string) =>
            Number(
                [...container.querySelectorAll('svg[viewBox] text')]
                    .find((node) => node.textContent === text)
                    ?.closest('g[data-x]')
                    ?.getAttribute('data-x'),
            );

        expect(xOf('Q1 2026')).toBeGreaterThan(xOf('Q4 2026'));
    });

    it('KPIS-B05: focuses the current period by dimming past bars and targets, highlighting its label, and allowing click selection', () => {
        const selected: string[] = [];
        const { container } = render(
            <TrendChart
                series={[
                    { key: '2026-3', label: 'Q3 2026', value: 17.2, target: 18, tone: 'caution' },
                    { key: '2026-4', label: 'Q4 2026', value: 16.8, target: 18, tone: 'caution' },
                ]}
                currentKey="2026-4"
                selectableKeys={['2026-3', '2026-4']}
                onSelect={(key) => selected.push(key)}
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );

        expect(container.querySelectorAll('[data-current-dot]')).toHaveLength(1);
        expect(container.querySelectorAll('[data-dimmed]')).toHaveLength(1);

        const bars = [...container.querySelectorAll('svg[viewBox] path[data-bar]')];
        // Past period group (bar + target) is dimmed while current period stays at full brightness.
        expect(bars[0]?.parentElement?.getAttribute('class')).toContain('opacity-45');
        expect(bars[1]?.parentElement?.getAttribute('class')).not.toContain('opacity-45');

        // Screen-reader table marks the current period row.
        expect(screen.getByRole('rowheader', { name: 'Q4 2026' }).getAttribute('aria-current')).toBe('true');
        expect(screen.getByRole('rowheader', { name: 'Q3 2026' }).getAttribute('aria-current')).toBeNull();

        // Clicking a selectable past period triggers onSelect.
        fireEvent.click(bars[0]!);
        expect(selected).toEqual(['2026-3']);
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

    it.each([
        ['positive', 'stroke-chart-good'],
        ['caution', 'stroke-chart-warn'],
        ['negative', 'stroke-chart-bad'],
    ] as const)('KPIS-B03 KPIS-B07: %s uses the chart palette on both arcs and the tip', (tone, stroke) => {
        const { container } = render(
            <>
                <MeterArc ratio={1.07} tone={tone} />
                <Gauge achievement={1.07} tone={tone} label="Achievement">
                    107%
                </Gauge>
            </>,
        );
        expect(container.querySelectorAll('.meter-arc.' + stroke)).toHaveLength(2);
        expect(container.querySelector('circle.' + stroke)).toBeTruthy();
    });

    it('KPIS-B03: both the card arc and detail gauge mirror in RTL to match reading direction', () => {
        const { container } = render(
            <>
                <MeterArc ratio={0.5} tone="caution" />
                <Gauge
                    achievement={0.5}
                    tone="caution"
                    label="50% of target · Partially achieved"
                    start="Current"
                    end="Target"
                >
                    50%
                </Gauge>
            </>,
        );

        const svgs = [...container.querySelectorAll('svg')];
        expect(svgs).toHaveLength(2);
        for (const svg of svgs) {
            expect(svg.getAttribute('class') ?? '').toContain('rtl:-scale-x-100');
        }
        expect(screen.getByRole('img', { name: '50% of target · Partially achieved' })).toBeTruthy();
        expect(container.querySelector('[dir="ltr"]')).toBeNull();
    });
});
