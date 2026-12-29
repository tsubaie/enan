import { cleanup, createEvent, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { Gauge, MeterArc } from './Meter';
import { TrendChart } from './TrendChart';

afterEach(cleanup);

const formatGap = (ratio: number) => `${Math.round(ratio * 100)}%`;
const labels = {
    period: 'Period',
    value: 'Reading',
    target: 'Target',
    noTarget: 'No target',
    gap: 'Against target',
    gapShare: 'Share',
    lowerIsBetter: 'Lower is better',
    caption: 'Readings and targets for Revenue',
};

describe('TrendChart', () => {
    it('KPIS-B05: every figure drawn is also in a table, with the target column only when one is set', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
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
        // The difference the callout shows is read out too.
        expect(screen.getByRole('row', { name: 'Q1 2026 40% 50% -10 -20%' })).toBeTruthy();
        const figure = (text: string) =>
            [...container.querySelectorAll('svg[viewBox] text')].find((node) => node.textContent === text);

        // Two bars, and each of the two targets written under its period.
        expect(container.querySelectorAll('svg[viewBox] path[data-bar]')).toHaveLength(2);
        expect(container.querySelectorAll('text[data-target]')).toHaveLength(2);
        expect(figure('Target 50%')).toBeTruthy();
        expect(figure('Target 60%')).toBeTruthy();
    });

    it('KPIS-B05: a negative reading is a bar as long as its size', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[{ key: '1', label: 'Q1 2026', value: -40, target: null }]}
                labels={labels}
                format={String}
            />,
        );

        expect(container.querySelector('svg[viewBox] path[data-bar]')?.getAttribute('d')).toBeTruthy();
    });

    it('KPIS-B05: a reading stands on its bar, in a bubble for the period being read', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[
                    { key: '1', label: 'Q1 2026', value: 40, target: null },
                    { key: '2', label: 'Q2 2026', value: 1, target: null },
                ]}
                currentKey="1"
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );
        const figure = (text: string) =>
            [...container.querySelectorAll('svg[viewBox] text')].find((node) => node.textContent === text);

        // The baseline is at 160, and the taller bar carries its figure higher.
        expect(Number(figure('1%')?.getAttribute('y'))).toBeLessThan(160);
        expect(Number(figure('40%')?.getAttribute('y'))).toBeLessThan(Number(figure('1%')?.getAttribute('y')));
        expect(figure('40%')?.getAttribute('class')).toContain('fill-bg');
        expect(figure('1%')?.getAttribute('class')).toContain('fill-text');
    });

    it('KPIS-B05: bars keep their performance colors on hover, lighter towards the top, and a target is written under its period', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[
                    { key: '1', label: 'Q1 2026', value: 4_000_000, target: 5_000_000, tone: 'negative' },
                    { key: '2', label: 'Q2 2026', value: 5_500_000, target: 6_000_000, tone: 'caution' },
                ]}
                labels={labels}
                format={(value) => `${value} SAR a quarter`}
            />,
        );
        const bars = [...container.querySelectorAll('svg[viewBox] path[data-bar]')];
        fireEvent.pointerEnter(bars[0]!);
        expect(screen.getByText('4000000 SAR a quarter', { selector: 'dd' })).toBeTruthy();
        const targets = [...container.querySelectorAll('svg[viewBox] text')].filter((node) =>
            /^Target [56]000000 SAR a quarter$/.test(node.textContent ?? ''),
        );

        const stops = bars.map((bar) => {
            const id = bar.getAttribute('fill')?.slice('url(#'.length, -1);
            const gradient = [...container.querySelectorAll('linearGradient')].find((node) => node.id === id);

            return [...(gradient?.children ?? [])].map((stop) => stop.getAttribute('style'));
        });

        expect(stops.map(([, bottom]) => bottom)).toEqual([
            'stop-color: var(--chart-bad);',
            'stop-color: var(--chart-warn);',
        ]);
        expect(stops.every(([top, bottom]) => top && top !== bottom)).toBe(true);
        expect(container.querySelector('g.opacity-40')).toBeNull();
        expect(targets.map((node) => node.getAttribute('text-anchor'))).toEqual(['middle', 'middle']);
    });

    it('KPIS-B05: each period keeps its own target, with compact labels', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[
                    { key: '1', label: 'Q1 2026', value: 4_200_000, target: 5_000_000 },
                    { key: '2', label: 'Q2 2026', value: 5_350_000, target: 5_000_000 },
                ]}
                labels={labels}
                format={(value) => `${value.toLocaleString('en')} SAR`}
                formatCompact={(value) => `${value / 1_000_000}M`}
            />,
        );

        expect(container.querySelectorAll('text[data-target]')).toHaveLength(2);
        expect(screen.getByRole('cell', { name: '5,350,000 SAR' })).toBeTruthy();
        const svgTexts = [...container.querySelectorAll('svg[viewBox] text')].map((node) => node.textContent);

        expect(svgTexts).toContain('4.2M');
        expect(svgTexts).toContain('5.35M');
        expect(svgTexts.filter((text) => text === 'Target 5M')).toHaveLength(2);
    });

    it('KPIS-B05: places earliest period on the right and latest on the left in RTL', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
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

    it('KPIS-B05: focuses the current period by dimming past bars and targets, and highlighting its label', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[
                    { key: '2026-3', label: 'Q3 2026', value: 17.2, target: 18, tone: 'caution' },
                    { key: '2026-4', label: 'Q4 2026', value: 16.8, target: 18, tone: 'caution' },
                ]}
                currentKey="2026-4"
                labels={labels}
                format={(value) => `${value}%`}
            />,
        );

        expect(container.querySelectorAll('[data-current-dot]')).toHaveLength(1);
        expect(container.querySelectorAll('[data-dimmed]')).toHaveLength(1);

        const bars = [...container.querySelectorAll('svg[viewBox] path[data-bar]')];
        // Past period group (bar + target) is dimmed while current period stays at full brightness.
        expect(bars[0]?.parentElement?.getAttribute('class')).toContain('opacity-70');
        expect(bars[1]?.parentElement?.getAttribute('class')).not.toContain('opacity-70');

        // Screen-reader table marks the current period row.
        expect(screen.getByRole('rowheader', { name: 'Q4 2026' }).getAttribute('aria-current')).toBe('true');
        expect(screen.getByRole('rowheader', { name: 'Q3 2026' }).getAttribute('aria-current')).toBeNull();

        // Pointing shows a period's figures; a press keeps them until the next press elsewhere.
        const callout = () => container.querySelector('[data-callout]')?.textContent;
        const column = bars[0]!.closest('.trend-col')!;
        fireEvent.pointerEnter(column);
        expect(callout()).toBe('Q3 2026Reading17.2%Target18%Against target-0.8Share-4%');
        fireEvent.pointerLeave(container.querySelector('.trend-chart')!);
        expect(callout()).toBeUndefined();
        fireEvent.click(column);
        expect(callout()).toContain('Q3 2026');
        fireEvent.pointerDown(document.body);
        expect(callout()).toBeUndefined();

        // A tap is a press alone, so a second one closes what the first opened.
        const tap = () => {
            const enter = createEvent.pointerEnter(column);
            Object.defineProperty(enter, 'pointerType', { value: 'touch' });
            fireEvent(column, enter);
            fireEvent.click(column);
        };
        tap();
        expect(callout()).toContain('Q3 2026');
        tap();
        expect(callout()).toBeUndefined();
    });

    it('KPIS-B05: past what the panel fits the drawing widens and a slider moves through it', () => {
        const chart = (count: number) => (
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={Array.from({ length: count }, (_, index) => ({
                    key: String(index),
                    label: `P${index}`,
                    value: 10 + index,
                    target: null,
                }))}
                labels={labels}
                format={String}
            />
        );
        const { container, rerender } = render(chart(4));
        expect(screen.queryByRole('slider')).toBeNull();

        rerender(chart(12));
        expect(container.querySelectorAll('svg[viewBox] path[data-bar]')).toHaveLength(12);
        expect(screen.getByRole('slider', { name: labels.caption })).toBeTruthy();
    });

    it('leaves the target out when no period has one', () => {
        render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[{ key: '1', label: 'Q1 2026', value: 40, target: null }]}
                labels={labels}
                format={String}
            />,
        );

        expect(screen.queryByRole('columnheader', { name: 'Target' })).toBeNull();
    });

    it('KPIS-B05: over the target is ahead of it, or behind it when lower is better', () => {
        const chart = (lowerIsBetter: boolean) => (
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                lowerIsBetter={lowerIsBetter}
                series={[{ key: '1', label: 'Q1 2026', value: 1150, target: 900 }]}
                labels={labels}
                format={String}
            />
        );
        const { container, rerender } = render(chart(false));
        fireEvent.click(container.querySelector('.trend-col')!);
        expect(container.querySelector('[data-callout]')?.textContent).toContain('Against target250Share28%');
        expect(screen.queryByText('Lower is better')).toBeNull();

        rerender(chart(true));
        expect(container.querySelector('[data-callout]')?.textContent).toContain('Against target-250Share-28%');
        // Said above the chart and again in its key.
        expect(screen.getAllByText('Lower is better')).toHaveLength(2);
    });

    it('KPIS-B05: the targets are one line with a dot a period, broken where there is none', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[50, 60, null, 80, 200].map((target, index) => ({
                    key: String(index),
                    label: `P${index}`,
                    value: 40,
                    target,
                }))}
                labels={labels}
                format={String}
            />,
        );
        const dots = [...container.querySelectorAll('[data-target-dot]')].map((dot) => Number(dot.getAttribute('cy')));

        expect(dots).toHaveLength(4);
        // A higher target stands higher, and the highest still fits the drawing.
        expect(dots).toEqual(dots.toSorted((a, b) => b - a));
        expect(Math.min(...dots)).toBeGreaterThan(0);
        expect(container.querySelectorAll('[data-target-line] path.stroke-chart-target')).toHaveLength(2);
    });

    it('KPIS-B05: a reading with no target takes no color, and says why', () => {
        const { container } = render(
            <TrendChart
                formatGap={formatGap}
                formatDifference={String}
                series={[
                    { key: '1', label: 'Q1 2026', value: 40, target: 50, tone: 'negative' },
                    { key: '2', label: 'Q2 2026', value: 40, target: null, tone: 'neutral' },
                    { key: '3', label: 'Q3 2026', value: null, target: null },
                ]}
                labels={labels}
                format={String}
            />,
        );

        expect(container.querySelectorAll('[data-unmeasured]')).toHaveLength(1);
        expect(container.querySelectorAll('[data-target-dot]')).toHaveLength(1);
        const notes = [...container.querySelectorAll('svg[viewBox] text')].filter(
            (node) => node.textContent === 'No target',
        );
        expect(notes).toHaveLength(1);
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
        // Only the tile's arc gives off light; the record's gauge is flat.
        expect(container.querySelectorAll('.meter-glow')).toHaveLength(1);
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
