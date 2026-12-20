import { type ReactNode } from 'react';

import { cn } from '@/lib/cn';

/** What a mark says about the figure it draws. The word beside it always says the same thing. */
export type Tone = 'positive' | 'caution' | 'negative' | 'neutral';

const strokes: Record<Tone, string> = {
    positive: 'stroke-chart-good',
    caution: 'stroke-chart-warn',
    negative: 'stroke-chart-bad',
    neutral: 'stroke-text-muted',
};

const ARC = { sweep: 240, radius: 38, width: 9, centre: 50 };

function arcPath(portion: number) {
    const start = 90 + (360 - ARC.sweep) / 2;
    const point = (degrees: number) => {
        const radians = (degrees * Math.PI) / 180;

        return [ARC.centre + ARC.radius * Math.cos(radians), ARC.centre + ARC.radius * Math.sin(radians)].map((value) =>
            value.toFixed(2),
        );
    };
    const [x1, y1] = point(start);
    const [x2, y2] = point(start + ARC.sweep * portion);

    return `M${x1},${y1} A${ARC.radius},${ARC.radius} 0 ${ARC.sweep * portion > 180 ? 1 : 0} 1 ${x2},${y2}`;
}

const portionOf = (ratio: number | null) => (ratio === null ? 0 : Math.min(Math.max(ratio, 0), 1));

// Ported from Enan's MeterArc (KPIS-B07): a proportion bent into an arc, for a scorecard tile. It
// is hidden from assistive technology, so the figure it paces is always printed beside it. It
// mirrors in RTL so every KPI chart fills in the page's reading direction.
export function MeterArc({ ratio, tone, className }: { ratio: number | null; tone: Tone; className?: string }) {
    const portion = portionOf(ratio);

    return (
        <svg viewBox="0 0 100 100" aria-hidden={true} className={cn('size-full rtl:-scale-x-100', className)}>
            <path d={arcPath(1)} fill="none" strokeWidth={ARC.width} strokeLinecap="round" className="stroke-border" />
            {portion > 0 && (
                <path
                    d={arcPath(portion)}
                    fill="none"
                    pathLength={1}
                    strokeWidth={ARC.width}
                    strokeLinecap="round"
                    className={cn('meter-arc', strokes[tone])}
                />
            )}
        </svg>
    );
}

type GaugeProps = {
    /** The proportion of the target reached, or null when there is none to draw. */
    achievement: number | null;
    tone: Tone;
    /** Renders a ghosted dashed track to signal an unconfigured target instead of an empty bar. */
    dashed?: boolean;
    /** What the arc says, in words. */
    label: string;
    /** The figures under the arc's two feet. */
    start?: ReactNode;
    end?: ReactNode;
    children: ReactNode;
};

const GAUGE = { cx: 112, cy: 110, radius: 88, width: 16 };

function gaugePoint(portion: number): [number, number] {
    const angle = Math.PI * (1 - portion);

    return [GAUGE.cx + GAUGE.radius * Math.cos(angle), GAUGE.cy - GAUGE.radius * Math.sin(angle)];
}

function gaugePath(portion: number) {
    const [x, y] = gaugePoint(portion);

    return `M ${GAUGE.cx - GAUGE.radius} ${GAUGE.cy} A ${GAUGE.radius} ${GAUGE.radius} 0 0 1 ${x.toFixed(2)} ${y.toFixed(2)}`;
}

// KPIS-B03: fill the arc from the reading edge in either direction, matching MeterArc and TrendChart.
export function Gauge({ achievement, tone, dashed = false, label, start, end, children }: GaugeProps) {
    const portion = portionOf(achievement);
    const [tipX, tipY] = gaugePoint(portion);

    return (
        <div className="grid min-w-0 w-full justify-items-center gap-2">
            <div className="relative grid justify-items-center">
                <svg
                    width={224}
                    height={124}
                    viewBox="0 0 224 124"
                    role="img"
                    aria-label={label}
                    className="block rtl:-scale-x-100"
                >
                    <path
                        d={gaugePath(1)}
                        fill="none"
                        strokeWidth={GAUGE.width}
                        strokeLinecap="round"
                        className={dashed ? 'stroke-text/[0.05]' : 'stroke-text/[0.08]'}
                    />
                    {dashed && portion === 0 && (
                        <path
                            d={gaugePath(1)}
                            fill="none"
                            strokeWidth={2}
                            strokeLinecap="round"
                            strokeDasharray="4 6"
                            data-dashed-track="true"
                            className="stroke-text/20"
                        />
                    )}
                    {portion > 0 && (
                        <>
                            <path
                                d={gaugePath(portion)}
                                fill="none"
                                pathLength={1}
                                strokeWidth={GAUGE.width}
                                strokeLinecap="round"
                                className={cn('meter-arc', strokes[tone])}
                            />
                            <circle
                                cx={tipX}
                                cy={tipY}
                                r={3.5}
                                fill="var(--surface)"
                                fillOpacity="0.88"
                                className={strokes[tone]}
                                strokeWidth={1.5}
                            />
                        </>
                    )}
                </svg>
                <div className="absolute inset-x-0 bottom-2 grid justify-items-center gap-1">{children}</div>
            </div>
            {(start || end) && (
                // 352px = 4 * GAUGE.radius (88px), so each column's center sits directly beneath its arc foot.
                <div className="grid w-full max-w-[352px] grid-cols-2 items-start justify-items-center text-center text-xs">
                    <span className="min-w-0 px-2 text-center">{start}</span>
                    <span className="min-w-0 px-2 text-center">{end}</span>
                </div>
            )}
        </div>
    );
}
