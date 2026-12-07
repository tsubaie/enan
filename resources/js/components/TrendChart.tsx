import { useId, useState, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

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
    /** Shorter form for labels drawn inside/beside bars; hover summary and table always use `format`. */
    formatCompact?: (value: number) => string;
    tone?: Tone | 'series';
    /** The periods run from the right, the way the page is read. */
    rtl?: boolean;
};

const TONES: readonly (Tone | 'series')[] = ['positive', 'caution', 'negative', 'neutral', 'series'];

const toneColors: Record<Tone | 'series', string> = {
    positive: 'var(--color-status-good)',
    caution: 'var(--color-status-warn)',
    negative: 'var(--color-status-bad)',
    neutral: 'var(--color-text-muted)',
    series: 'var(--color-accent)',
};

const VIEW = { width: 560, height: 188, top: 22, bottom: 26, side: 14 };
const BAR = { widest: 54, cap: 8 };
const GRID_STEPS = [0.25, 0.5, 0.75];
const readingInk = 'fill-text text-[12.5px] font-semibold tabular-nums';
const readingAbove = 'fill-text text-[12.5px] font-semibold tabular-nums';
// About what one character of a figure takes at this size: enough to tell whether it fits its bar.
const CHARACTER = 6.8;

// Ported from Enan's TrendChart (KPIS-B05): a luminous gradient bar per period for the reading, in
// the colour of that period's status, and each period's target as a discrete fine dashed tick
// across its column. Subtle horizontal hairlines anchor the vertical scale; hovering a period
// softly focuses its column and surfaces its exact figures in the header.
export function TrendChart({ series, labels, format, formatCompact, tone = 'series', rtl = false }: Props) {
    const id = useId();
    const [active, setActive] = useState<string | null>(null);
    const compact = formatCompact ?? format;
    const hasTarget = series.some((point) => point.target !== null);
    const top =
        Math.max(1, ...series.flatMap((point) => [Math.abs(point.value ?? 0), Math.abs(point.target ?? 0)])) * 1.12;
    const viewWidth = Math.min(VIEW.width, Math.max(360, series.length * 100));
    const floor = VIEW.height - VIEW.bottom;
    const plotHeight = floor - VIEW.top;
    const plotStart = VIEW.side;
    const plotEnd = viewWidth - VIEW.side;
    const slot = (plotEnd - plotStart) / series.length;
    const bar = Math.min(BAR.widest, slot * 0.62);
    const reach = bar / 2 + 4;
    const centre = (index: number) => plotStart + slot * ((rtl ? series.length - 1 - index : index) + 0.5);
    const height = (value: number) => (Math.abs(value) / top) * plotHeight;
    const marks = series.map((point, index) => {
        const tall = point.value === null ? 0 : height(point.value);
        const reading = point.value === null ? null : format(point.value);
        const readingShort = point.value === null ? null : compact(point.value);
        const resolvedTone = point.tone ?? tone;

        return {
            point,
            resolvedTone,
            x: centre(index),
            tall,
            reading,
            readingShort,
            set: setting(readingShort ?? '', { width: bar, height: tall }),
            aim:
                point.target === null
                    ? null
                    : { y: floor - height(point.target), text: format(point.target), short: compact(point.target) },
        };
    });
    const room = Math.min(slot - reach * 2 - 22, VIEW.side + slot / 2 - reach - 8);
    const beside = marks.every(({ aim }) => aim === null || aim.short.length * CHARACTER <= room);
    const hovered = marks.find((mark) => mark.point.key === active);

    return (
        <figure className="m-0 grid gap-1">
            {(hasTarget || hovered) && (
                <figcaption className="flex min-h-5 flex-wrap items-center justify-between gap-x-4 gap-y-1 px-1 text-xs text-text-muted">
                    {hasTarget ? (
                        <Key label={labels.target}>
                            <line
                                x1={1}
                                x2={15}
                                y1={5}
                                y2={5}
                                strokeWidth={1.5}
                                strokeDasharray="3 2.5"
                                strokeLinecap="round"
                                className="stroke-text/75"
                            />
                        </Key>
                    ) : (
                        <span />
                    )}
                    {hovered && (
                        <span className="flex flex-wrap items-center gap-x-2 text-[0.75rem] tabular-nums">
                            <span className="font-medium text-text">{hovered.point.label}</span>
                            {hovered.reading !== null && (
                                <>
                                    <span aria-hidden={true} className="text-text-muted/40">
                                        ·
                                    </span>
                                    <span>
                                        {labels.value}:{' '}
                                        <strong className="font-semibold text-text">{hovered.reading}</strong>
                                    </span>
                                </>
                            )}
                            {hovered.aim !== null && (
                                <>
                                    <span aria-hidden={true} className="text-text-muted/40">
                                        ·
                                    </span>
                                    <span>
                                        {labels.target}:{' '}
                                        <strong className="font-medium text-text/90">{hovered.aim.text}</strong>
                                    </span>
                                </>
                            )}
                        </span>
                    )}
                </figcaption>
            )}
            <svg
                viewBox={`0 0 ${viewWidth} ${VIEW.height}`}
                aria-hidden={true}
                className="h-52 w-full select-none"
                onMouseLeave={() => setActive(null)}
            >
                <defs>
                    {TONES.map((name) => (
                        <linearGradient key={name} id={`${id}-${name}`} x1="0" y1="0" x2="0" y2="1">
                            <stop offset="0%" stopColor={toneColors[name]} stopOpacity="0.82" />
                            <stop offset="55%" stopColor={toneColors[name]} stopOpacity="0.46" />
                            <stop offset="100%" stopColor={toneColors[name]} stopOpacity="0.14" />
                        </linearGradient>
                    ))}
                </defs>
                {GRID_STEPS.map((ratio) => {
                    const y = floor - plotHeight * ratio;

                    return (
                        <line
                            key={ratio}
                            x1={plotStart}
                            x2={plotEnd}
                            y1={y}
                            y2={y}
                            strokeDasharray="3 4"
                            className="stroke-text/[0.07]"
                        />
                    );
                })}
                <line x1={plotStart} x2={plotEnd} y1={floor} y2={floor} className="stroke-border/60" />
                {marks.map(({ point, resolvedTone, x, tall, readingShort, set, aim }) => {
                    const dimmed = active !== null && active !== point.key;
                    const barX = x - bar / 2;
                    const barY = floor - tall;
                    const radius = Math.min(BAR.cap, bar / 2, tall);
                    const avoidY = aim?.y ?? null;

                    return (
                        <g
                            key={point.key}
                            className={cn('transition-opacity duration-150', dimmed ? 'opacity-40' : 'opacity-100')}
                            onMouseEnter={() => setActive(point.key)}
                        >
                            {/* Transparent column hit zone so hovering anywhere in the period focuses it smoothly. */}
                            <rect
                                x={x - slot / 2}
                                y={0}
                                width={slot}
                                height={VIEW.height}
                                className="fill-transparent"
                            />
                            {point.value !== null && tall > 0 && (
                                <>
                                    <path
                                        d={roundedTopBar(barX, barY, bar, tall, radius)}
                                        fill={`url(#${id}-${resolvedTone})`}
                                        data-bar={true}
                                        data-tone={resolvedTone}
                                    />
                                    <path
                                        d={roundedTopCap(barX, barY, bar, radius)}
                                        fill="none"
                                        stroke={toneColors[resolvedTone]}
                                        strokeOpacity="0.85"
                                        strokeWidth={1.25}
                                        strokeLinecap="round"
                                    />
                                </>
                            )}
                            {readingShort !== null && (
                                <Reading
                                    text={readingShort}
                                    set={set}
                                    x={x}
                                    floor={floor}
                                    tall={tall}
                                    avoidY={avoidY}
                                />
                            )}
                            {aim !== null && (
                                <>
                                    <line
                                        x1={x - reach}
                                        x2={x + reach}
                                        y1={aim.y}
                                        y2={aim.y}
                                        strokeWidth={1.5}
                                        strokeDasharray="3 3"
                                        strokeLinecap="round"
                                        className="stroke-text/75"
                                        data-target={true}
                                    />
                                    <circle cx={x - reach} cy={aim.y} r={1.75} className="fill-text/80" />
                                    <circle cx={x + reach} cy={aim.y} r={1.75} className="fill-text/80" />
                                    {beside ? (
                                        <text
                                            x={x - reach - 6}
                                            y={aim.y}
                                            direction="ltr"
                                            textAnchor="end"
                                            dominantBaseline="central"
                                            className="fill-text-muted/90 text-[11.5px] font-medium tabular-nums"
                                        >
                                            {aim.short}
                                        </text>
                                    ) : (
                                        <text
                                            x={x}
                                            y={Math.min(aim.y - 8, floor - tall - (set === 'above' ? 22 : 8))}
                                            textAnchor="middle"
                                            className="fill-text-muted/90 text-[11.5px] font-medium tabular-nums"
                                        >
                                            {aim.short}
                                        </text>
                                    )}
                                </>
                            )}
                            <text
                                x={x}
                                y={VIEW.height - 8}
                                textAnchor="middle"
                                className={cn(
                                    'text-[11.5px] tabular-nums transition-colors',
                                    active === point.key ? 'fill-text font-medium' : 'fill-text-muted',
                                )}
                            >
                                {point.label}
                            </text>
                        </g>
                    );
                })}
            </svg>
            {/* The same figures as a table, for a reader who is not shown the drawing. */}
            <div className="sr-only">
                <table>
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
            </div>
        </figure>
    );
}

/** A bar with rounded top corners and a flat foot resting cleanly on the baseline. */
function roundedTopBar(x: number, y: number, width: number, height: number, r: number): string {
    return [
        `M ${x} ${y + height}`,
        `V ${y + r}`,
        `A ${r} ${r} 0 0 1 ${x + r} ${y}`,
        `H ${x + width - r}`,
        `A ${r} ${r} 0 0 1 ${x + width} ${y + r}`,
        `V ${y + height}`,
        'Z',
    ].join(' ');
}

/** A crisp luminous highlight tracing just the rounded top edge of a bar. */
function roundedTopCap(x: number, y: number, width: number, r: number): string {
    return [
        `M ${x + 0.5} ${y + r}`,
        `A ${r} ${r} 0 0 1 ${x + r} ${y + 0.5}`,
        `H ${x + width - r}`,
        `A ${r} ${r} 0 0 1 ${x + width - 0.5} ${y + r}`,
    ].join(' ');
}

type Setting = 'across' | 'above';

/** Where a bar's figure goes: horizontally across its foot, or on top when the bar is too small or narrow. */
function setting(text: string, bar: { width: number; height: number }): Setting {
    const wide = text.length * CHARACTER;

    return wide <= bar.width - 4 && bar.height >= 22 ? 'across' : 'above';
}

function Reading({
    text,
    set,
    x,
    floor,
    tall,
    avoidY,
}: {
    text: string;
    set: Setting;
    x: number;
    floor: number;
    tall: number;
    avoidY: number | null;
}) {
    if (set === 'above') {
        const baseY = floor - tall - 7;
        const y = avoidY !== null && Math.abs(baseY - avoidY) < 12 ? Math.min(baseY, avoidY - 8) : baseY;

        return (
            <text x={x} y={y} textAnchor="middle" className={readingAbove}>
                {text}
            </text>
        );
    }

    return (
        <text x={x} y={floor - 9} textAnchor="middle" className={readingInk}>
            {text}
        </text>
    );
}

function Key({ label, children }: { label: string; children: ReactNode }) {
    return (
        <span className="inline-flex items-center gap-1.5">
            <svg width={16} height={10} aria-hidden={true} className="shrink-0">
                {children}
            </svg>
            {label}
        </span>
    );
}
