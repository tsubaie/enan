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

// The band the gauge is drawn in, with its four corners at the feet rounded a little. Both arcs
// are clipped to it, because a round line cap would be a full half circle and reach past the feet.
const gaugeBand = (() => {
    const { centre: o, corner } = GAUGE;
    const outer = GAUGE.radius + GAUGE.width / 2;
    const inner = GAUGE.radius - GAUGE.width / 2;
    // Where each corner's circle touches the foot line (x) and its arc (x, y), from the centre.
    const outerFoot = Math.sqrt((outer - corner) ** 2 - corner ** 2);
    const innerFoot = Math.sqrt((inner + corner) ** 2 - corner ** 2);
    const outerArc = [(outerFoot * outer) / (outer - corner), (corner * outer) / (outer - corner)] as const;
    const innerArc = [(innerFoot * inner) / (inner + corner), (corner * inner) / (inner + corner)] as const;
    const at = (x: number, y = 0) => `${(o + x).toFixed(2)} ${(o - y).toFixed(2)}`;
    const round = `A ${corner} ${corner} 0 0 1`;

    return [
        `M ${at(-outerFoot)}`,
        `${round} ${at(-outerArc[0], outerArc[1])}`,
        `A ${outer} ${outer} 0 0 1 ${at(outerArc[0], outerArc[1])}`,
        `${round} ${at(outerFoot)}`,
        `L ${at(innerFoot)}`,
        `${round} ${at(innerArc[0], innerArc[1])}`,
        `A ${inner} ${inner} 0 0 0 ${at(-innerArc[0], innerArc[1])}`,
        `${round} ${at(-innerFoot)}`,
        'Z',
    ].join(' ');
})();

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
                    <clipPath id={band}>
                        <path d={gaugeBand} />
                    </clipPath>
                    <g clipPath={`url(#${band})`}>
                        <path d={gaugePath(1)} fill="none" strokeWidth={GAUGE.width} className="stroke-border" />
                        {portion > 0 && (
                            <path
                                // The arc travels between two readings in place; a new one draws itself.
                                d={gaugePath(portion)}
                                fill="none"
                                pathLength={1}
                                strokeWidth={GAUGE.width}
                                className={cn('meter-arc', strokes[tone])}
                            />
                        )}
                    </g>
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
