import type { ReactNode } from 'react';

import type { Tone } from './Meter';

export type TrendPoint = {
    key: string;
    label: string;
    value: number | null;
    target: number | null;
    /** What this period's own reading says against its own target; the chart's tone when left out. */
    tone?: Tone | 'series' | undefined;
};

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
const BAR = { widest: 64, cap: 4 };
const figure = 'fill-text-muted text-[11px] tabular-nums';
const onBar = 'fill-on-accent text-[11px] font-medium tabular-nums';
// About what one character of a figure takes at this size: enough to tell whether it fits its bar.
const CHARACTER = 6.2;

// Ported from Enan's TrendChart (KPIS-B05): a bar a period for the reading, in the colour of what
// that period's reading says, and each period's target as a tick across its own bar: a target is
// a figure a period, not one line moving through time. Each mark carries its own figure, so there
// is no value axis to read across to: the reading inside its bar at the foot, and the target at
// the left end of its tick, or over the tick where the bars stand too close for that. A reading
// too long for the bar's width runs up the bar, and a bar too short for it carries it on top.
// Drawn as plain SVG: the original's chart library is not a dependency of this application, so a
// mark has no tooltip here; the figures and the table under it say the same.
export function TrendChart({ series, labels, format, tone = 'series', rtl = false }: Props) {
    const hasTarget = series.some((point) => point.target !== null);
    const top =
        Math.max(1, ...series.flatMap((point) => [Math.abs(point.value ?? 0), Math.abs(point.target ?? 0)])) * 1.25;
    const floor = VIEW.height - VIEW.bottom;
    const slot = (VIEW.width - VIEW.side * 2) / series.length;
    const bar = Math.min(BAR.widest, slot * 0.7);
    // A target's tick reaches a little past its bar on both sides.
    const reach = bar / 2 + 7;
    const centre = (index: number) => VIEW.side + slot * ((rtl ? series.length - 1 - index : index) + 0.5);
    const height = (value: number) => (Math.abs(value) / top) * (floor - VIEW.top);
    const marks = series.map((point, index) => {
        const tall = point.value === null ? 0 : height(point.value);
        const reading = point.value === null ? null : format(point.value);

        return {
            point,
            x: centre(index),
            tall,
            reading,
            set: setting(reading ?? '', { width: bar, height: tall }),
            aim: point.target === null ? null : { y: floor - height(point.target), text: format(point.target) },
        };
    });
    // A target's figure stands at the left end of its tick when every one of them has the room:
    // between two ticks, and between the first tick and the drawing's edge.
    const room = Math.min(slot - reach * 2 - 8, VIEW.side + slot / 2 - reach - 5);
    const beside = marks.every(({ aim }) => aim === null || aim.text.length * CHARACTER <= room);

    return (
        <figure className="m-0 grid gap-2">
            {hasTarget && (
                <figcaption className="flex flex-wrap items-center gap-4 text-xs text-text-muted">
                    <Key label={labels.target}>
                        <line
                            x1={1}
                            x2={13}
                            y1={5}
                            y2={5}
                            strokeWidth={2}
                            strokeLinecap="round"
                            className="stroke-text"
                        />
                    </Key>
                </figcaption>
            )}
            <svg viewBox={`0 0 ${VIEW.width} ${VIEW.height}`} aria-hidden={true} className="h-60 w-full">
                <line x1={0} x2={VIEW.width} y1={floor} y2={floor} className="stroke-border" />
                {marks.map(({ point, x, tall, reading, set, aim }) => (
                    <g key={point.key}>
                        {point.value !== null && (
                            <rect
                                x={x - bar / 2}
                                y={floor - tall}
                                width={bar}
                                height={tall}
                                rx={BAR.cap}
                                className={fills[point.tone ?? tone]}
                            />
                        )}
                        {reading !== null && <Reading text={reading} set={set} x={x} floor={floor} tall={tall} />}
                        {aim !== null && (
                            <>
                                {/* A rim in the surface's colour keeps the tick readable where it crosses its bar. */}
                                <line
                                    x1={x - reach}
                                    x2={x + reach}
                                    y1={aim.y}
                                    y2={aim.y}
                                    strokeWidth={5}
                                    strokeLinecap="round"
                                    className="stroke-surface"
                                />
                                <line
                                    x1={x - reach}
                                    x2={x + reach}
                                    y1={aim.y}
                                    y2={aim.y}
                                    strokeWidth={2}
                                    strokeLinecap="round"
                                    className="stroke-text"
                                    data-target={true}
                                />
                                {beside ? (
                                    <text
                                        x={x - reach - 5}
                                        y={aim.y}
                                        // The figure's right edge meets the tick, whichever way the page's text runs.
                                        textAnchor={rtl ? 'start' : 'end'}
                                        dominantBaseline="central"
                                        className={figure}
                                    >
                                        {aim.text}
                                    </text>
                                ) : (
                                    <text
                                        x={x}
                                        y={Math.min(aim.y - 9, floor - tall - (set === 'above' ? 20 : 6))}
                                        textAnchor="middle"
                                        className={figure}
                                    >
                                        {aim.text}
                                    </text>
                                )}
                            </>
                        )}
                        <text x={x} y={VIEW.height - 8} textAnchor="middle" className={figure}>
                            {point.label}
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

type Setting = 'across' | 'along' | 'above';

/** Where a bar's figure goes: across its foot, running up it, or on top of a bar too small for it. */
function setting(text: string, bar: { width: number; height: number }): Setting {
    const wide = text.length * CHARACTER;

    if (wide <= bar.width - 8 && bar.height >= 20) {
        return 'across';
    }

    return bar.height >= wide + 14 ? 'along' : 'above';
}

function Reading({
    text,
    set,
    x,
    floor,
    tall,
}: {
    text: string;
    set: Setting;
    x: number;
    floor: number;
    tall: number;
}) {
    if (set === 'above') {
        return (
            <text x={x} y={floor - tall - 6} textAnchor="middle" className={figure}>
                {text}
            </text>
        );
    }

    if (set === 'across') {
        return (
            <text x={x} y={floor - 8} textAnchor="middle" className={onBar}>
                {text}
            </text>
        );
    }

    // Anchored at its middle, so it reads the same whichever way the page's text runs.
    const middle = floor - 8 - (text.length * CHARACTER) / 2;

    return (
        <text
            x={x}
            y={middle}
            textAnchor="middle"
            dominantBaseline="central"
            transform={`rotate(-90 ${x} ${middle})`}
            className={onBar}
        >
            {text}
        </text>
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
