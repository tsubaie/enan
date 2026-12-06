import type { ReactNode } from 'react';

import type { Tone } from './Meter';

export type TrendPoint = { key: string; label: string; value: number | null; target: number | null };

type Props = {
    series: TrendPoint[];
    labels: { period: string; value: string; target: string; caption: string };
    format: (value: number) => string;
    tone?: Tone | 'series';
    /** The periods run from the right, the way the page is read. */
    rtl?: boolean;
};

const fills: Record<Tone | 'series', string> = {
    positive: 'fill-status-good',
    caution: 'fill-status-warn',
    negative: 'fill-status-bad',
    neutral: 'fill-text-muted',
    series: 'fill-accent',
};

const VIEW = { width: 560, height: 240, top: 34, bottom: 26, side: 12 };
const BAR = { wide: 56, narrow: 36, cap: 4 };
const figure = 'fill-text-muted text-[11px] tabular-nums';

// Ported from Enan's TrendChart (KPIS-B05): a bar a period for the reading, and the targets as a
// line of dots over them, each mark carrying its own figure, so there is no value axis to read
// across to. Drawn as plain SVG: the original's chart library is not a dependency of this
// application, so a mark has no tooltip here; the figures and the table under it say the same.
export function TrendChart({ series, labels, format, tone = 'series', rtl = false }: Props) {
    const hasTarget = series.some((point) => point.target !== null);
    const top =
        Math.max(1, ...series.flatMap((point) => [Math.abs(point.value ?? 0), Math.abs(point.target ?? 0)])) * 1.25;
    const floor = VIEW.height - VIEW.bottom;
    const slot = (VIEW.width - VIEW.side * 2) / series.length;
    const bar = Math.min(series.length < 4 ? BAR.wide : BAR.narrow, slot * 0.7);
    const centre = (index: number) => VIEW.side + slot * ((rtl ? series.length - 1 - index : index) + 0.5);
    const height = (value: number) => (Math.abs(value) / top) * (floor - VIEW.top);
    const targets = series.flatMap((point, index) =>
        point.target === null ? [] : [{ x: centre(index), y: floor - height(point.target), point }],
    );

    return (
        <figure className="m-0 grid gap-2">
            <figcaption className="flex flex-wrap items-center gap-4 text-xs text-text-muted">
                <Key label={labels.value}>
                    <rect x={0} y={0} width={14} height={10} rx={2} className={fills[tone]} />
                </Key>
                {hasTarget && (
                    <Key label={labels.target}>
                        <circle cx={5} cy={5} r={4} className="fill-text-muted" />
                    </Key>
                )}
            </figcaption>
            <svg viewBox={`0 0 ${VIEW.width} ${VIEW.height}`} aria-hidden={true} className="h-60 w-full">
                <line x1={0} x2={VIEW.width} y1={floor} y2={floor} className="stroke-border" />
                {series.map((point, index) => (
                    <g key={point.key}>
                        {point.value !== null && (
                            <>
                                <rect
                                    x={centre(index) - bar / 2}
                                    y={floor - height(point.value)}
                                    width={bar}
                                    height={height(point.value)}
                                    rx={BAR.cap}
                                    className={fills[tone]}
                                />
                                <text
                                    x={centre(index)}
                                    y={floor - height(point.value) - 6}
                                    textAnchor="middle"
                                    className={figure}
                                >
                                    {format(point.value)}
                                </text>
                            </>
                        )}
                        <text x={centre(index)} y={VIEW.height - 8} textAnchor="middle" className={figure}>
                            {point.label}
                        </text>
                    </g>
                ))}
                {targets.length > 1 && (
                    <polyline
                        points={targets.map(({ x, y }) => `${x},${y}`).join(' ')}
                        fill="none"
                        strokeWidth={2}
                        className="stroke-text-muted"
                    />
                )}
                {targets.map(({ x, y, point }) => (
                    <g key={point.key}>
                        <circle cx={x} cy={y} r={4} strokeWidth={2} className="fill-text-muted stroke-surface" />
                        <text x={x} y={y - 20} textAnchor="middle" className={figure}>
                            {format(point.target ?? 0)}
                        </text>
                    </g>
                ))}
            </svg>
            {/* The same figures as a table, for a reader who is not shown the drawing. */}
            <table className="sr-only">
                <caption>{labels.caption}</caption>
                <thead>
                    <tr>
                        <th scope="col">{labels.period}</th>
                        <th scope="col">{labels.value}</th>
                        {hasTarget && <th scope="col">{labels.target}</th>}
                    </tr>
                </thead>
                <tbody>
                    {series.map((point) => (
                        <tr key={point.key}>
                            <th scope="row">{point.label}</th>
                            <td>{point.value === null ? '' : format(point.value)}</td>
                            {hasTarget && <td>{point.target === null ? '' : format(point.target)}</td>}
                        </tr>
                    ))}
                </tbody>
            </table>
        </figure>
    );
}

function Key({ label, children }: { label: string; children: ReactNode }) {
    return (
        <span className="inline-flex items-center gap-1.5">
            <svg width={14} height={10} aria-hidden={true} className="shrink-0">
                {children}
            </svg>
            {label}
        </span>
    );
}
