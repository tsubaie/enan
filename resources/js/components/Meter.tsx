import { useId, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

/** What a mark says about the figure it draws. The word beside it always says the same thing. */
export type Tone = 'positive' | 'caution' | 'negative' | 'neutral';

const strokes: Record<Tone, string> = {
    positive: 'stroke-status-good',
    caution: 'stroke-status-warn',
    negative: 'stroke-status-bad',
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
// is hidden from assistive technology, so the figure it paces is always printed beside it. It does
// not mirror in RTL: a gauge fills clockwise in every language.
export function MeterArc({ ratio, tone, className }: { ratio: number | null; tone: Tone; className?: string }) {
    const portion = portionOf(ratio);

    return (
        <svg viewBox="0 0 100 100" aria-hidden={true} className={cn('size-full', className)}>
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
    /** What the arc says, in words. */
    label: string;
    /** The figures under the arc's two feet. */
    start?: ReactNode;
    end?: ReactNode;
    children: ReactNode;
};

const GAUGE = { centre: 104, radius: 83, width: 26, corner: 6 };

// A closed band along the gauge from its first foot to `portion`, drawn `corner` inside the gauge's
// own edges. Stroked that wide with round joins it is the gauge's shape with every corner rounded a
// little, and each arc is masked by its own: a round line cap would be a full half circle instead.
function gaugeBand(portion: number) {
    const { centre: o, corner } = GAUGE;
    const outer = GAUGE.radius + GAUGE.width / 2 - corner;
    const inner = GAUGE.radius - GAUGE.width / 2 + corner;
    // An end sits `corner` inside the gauge's own end, at either radius.
    const inset = (radius: number) => Math.asin(corner / radius);
    // The shortest band that still has two ends.
    const end = Math.PI * (1 - Math.max(portion, 0.06));
    const at = (radius: number, angle: number) =>
        `${(o + radius * Math.cos(angle)).toFixed(2)} ${(o - radius * Math.sin(angle)).toFixed(2)}`;

    return [
        `M ${at(outer, Math.PI - inset(outer))}`,
        `A ${outer} ${outer} 0 0 1 ${at(outer, end + inset(outer))}`,
        `L ${at(inner, end + inset(inner))}`,
        `A ${inner} ${inner} 0 0 0 ${at(inner, Math.PI - inset(inner))}`,
        'Z',
    ].join(' ');
}

function GaugeMask({ id, portion }: { id: string; portion: number }) {
    return (
        <mask id={id} maskUnits="userSpaceOnUse" x={0} y={0} width={208} height={116}>
            <path
                d={gaugeBand(portion)}
                fill="white"
                stroke="white"
                strokeWidth={GAUGE.corner * 2}
                strokeLinejoin="round"
            />
        </mask>
    );
}

function gaugePath(portion: number) {
    const angle = Math.PI * (1 - portion);
    const x = GAUGE.centre + GAUGE.radius * Math.cos(angle);
    const y = GAUGE.centre - GAUGE.radius * Math.sin(angle);

    return `M ${GAUGE.centre - GAUGE.radius} ${GAUGE.centre} A ${GAUGE.radius} ${GAUGE.radius} 0 0 1 ${x.toFixed(2)} ${y.toFixed(2)}`;
}

// Ported from Enan's Gauge (KPIS-B03): a half circle spanning the two figures it compares, with
// the answer inside it. Drawn here as two SVG paths: the original's chart library is not a
// dependency of this application. It fills from the edge the reader starts at, so it mirrors in RTL.
export function Gauge({ achievement, tone, label, start, end, children }: GaugeProps) {
    const portion = portionOf(achievement);
    const band = useId();

    return (
        <div className="grid justify-items-center gap-1.5">
            <div className="relative grid justify-items-center">
                <svg
                    width={208}
                    height={116}
                    viewBox="0 0 208 116"
                    role="img"
                    aria-label={label}
                    className="block rtl:-scale-x-100"
                >
                    <GaugeMask id={`${band}-track`} portion={1} />
                    <path
                        d={gaugePath(1)}
                        fill="none"
                        strokeWidth={GAUGE.width}
                        mask={`url(#${band}-track)`}
                        className="stroke-border"
                    />
                    {portion > 0 && (
                        <>
                            <GaugeMask id={`${band}-fill`} portion={portion} />
                            <path
                                // The arc travels between two readings in place; a new one draws itself.
                                d={gaugePath(portion)}
                                fill="none"
                                pathLength={1}
                                strokeWidth={GAUGE.width}
                                mask={`url(#${band}-fill)`}
                                className={cn('meter-arc', strokes[tone])}
                            />
                        </>
                    )}
                </svg>
                <div className="absolute inset-x-0 bottom-1 grid justify-items-center gap-1">{children}</div>
            </div>
            {(start || end) && (
                <div className="flex w-52 items-start justify-between gap-3 text-xs">
                    <span className="min-w-0 text-start">{start}</span>
                    <span className="min-w-0 text-end">{end}</span>
                </div>
            )}
        </div>
    );
}
