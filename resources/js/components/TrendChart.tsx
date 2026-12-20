import { useState, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

import type { Tone } from './Meter';

const barFill: Record<Tone, string> = {
    positive: 'fill-chart-good',
    caution: 'fill-chart-warn',
    negative: 'fill-chart-bad',
    neutral: 'fill-text-muted',
};

export type TrendPoint = {
    key: string;
    label: string;
    value: number | null;
    target: number | null;
    tone?: Tone | undefined;
};

type Props = {
    series: TrendPoint[];
    labels: { period: string; value: string; target: string; caption: string };
    format: (value: number) => string;
    /** Shorter form for labels drawn inside/beside bars; hover summary and table always use `format`. */
    formatCompact?: (value: number) => string;
    /** The periods run from the right, the way the page is read. */
    rtl?: boolean;
    /** Highlights the active/current period column while gently softening historical bars. */
    currentKey?: string;
    /** Keys the user may click to focus in the record's period view. */
    selectableKeys?: string[];
    onSelect?: (key: string) => void;
};

const barInk: Record<Tone, string> = {
    positive: 'text-white',
    caution: 'text-black',
    negative: 'text-white',
    neutral: 'text-surface',
};

const VIEW = { width: 560, height: 194, top: 22, bottom: 32, side: 14 };
const BAR = { widest: 54, cap: 8 };
const GRID_STEPS = [0.25, 0.5, 0.75];
const readingInk = 'fill-current text-[12.5px] font-semibold tabular-nums';
const readingAbove = 'fill-text text-[12.5px] font-semibold tabular-nums';
// About what one character of a figure takes at this size: enough to tell whether it fits its bar.
const CHARACTER = 6.8;

// KPIS-B05: compare readings on one scale. Each period has its own target tick.
export function TrendChart({
    series,
    labels,
    format,
    formatCompact,
    rtl = false,
    currentKey,
    selectableKeys,
    onSelect,
}: Props) {
    const [active, setActive] = useState<string | null>(null);
    const compact = formatCompact ?? format;
    const hasTarget = series.some((point) => point.target !== null);
    const hasCurrent = currentKey !== undefined && series.some((point) => point.key === currentKey);
    const selectable = selectableKeys ? new Set(selectableKeys) : null;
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

        return {
            point,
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
    const currentMark = hasCurrent ? marks.find((mark) => mark.point.key === currentKey) : undefined;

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
                className="trend-chart h-52 w-full select-none"
                onMouseLeave={() => setActive(null)}
            >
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
                            className="stroke-text/[0.035]"
                        />
                    );
                })}
                <line x1={plotStart} x2={plotEnd} y1={floor} y2={floor} className="stroke-border/60" />
                {marks.map(({ point, x, tall, readingShort, set, aim }) => {
                    const barX = -bar / 2;
                    const barY = floor - tall;
                    const radius = Math.min(BAR.cap, bar / 2, tall);
                    const avoidY = aim?.y ?? null;
                    const isCurrent = hasCurrent && point.key === currentKey;
                    const isHovered = active === point.key;
                    const muted = hasCurrent && !isCurrent && !isHovered;
                    const canSelect = Boolean(onSelect && (!selectable || selectable.has(point.key)));

                    return (
                        <g
                            key={point.key}
                            style={{ transform: `translateX(${x}px)` }}
                            className={cn('trend-col trend-col-enter', canSelect && 'cursor-pointer')}
                            data-x={x}
                            data-current={isCurrent || undefined}
                            onMouseEnter={() => setActive(point.key)}
                            onClick={canSelect ? () => onSelect?.(point.key) : undefined}
                        >
                            {/* Transparent column hit zone so hovering anywhere in the period focuses it smoothly. */}
                            <rect x={-slot / 2} y={0} width={slot} height={VIEW.height} className="fill-transparent" />
                            <g
                                className={cn(
                                    barInk[point.tone ?? 'neutral'],
                                    hasCurrent && 'transition-opacity duration-200',
                                    muted && 'opacity-45',
                                )}
                                data-dimmed={muted || undefined}
                            >
                                {point.value !== null && tall > 0 && (
                                    <path
                                        d={roundedTopBar(barX, barY, bar, tall, radius)}
                                        className={barFill[point.tone ?? 'neutral']}
                                        data-bar={true}
                                    />
                                )}
                                {readingShort !== null && (
                                    <Reading
                                        text={readingShort}
                                        set={set}
                                        x={0}
                                        floor={floor}
                                        tall={tall}
                                        avoidY={avoidY}
                                    />
                                )}
                                {aim !== null && (
                                    <g style={{ transform: `translateY(${aim.y}px)` }} className="trend-target">
                                        <line
                                            x1={-reach}
                                            x2={reach}
                                            y1={0}
                                            y2={0}
                                            strokeWidth={1.5}
                                            strokeDasharray="3 3"
                                            strokeLinecap="round"
                                            className={aim.y > barY ? 'stroke-current/85' : 'stroke-text/75'}
                                            data-target={true}
                                        />
                                        <circle cx={-reach} cy={0} r={1.75} className="fill-text/80" />
                                        <circle cx={reach} cy={0} r={1.75} className="fill-text/80" />
                                        {beside ? (
                                            <text
                                                x={-reach - 6}
                                                y={0}
                                                direction="ltr"
                                                textAnchor="end"
                                                dominantBaseline="central"
                                                className="fill-text-muted/90 text-[11.5px] font-medium tabular-nums"
                                            >
                                                {aim.short}
                                            </text>
                                        ) : (
                                            <text
                                                x={0}
                                                y={Math.min(-8, floor - tall - (set === 'above' ? 22 : 8) - aim.y)}
                                                textAnchor="middle"
                                                className="fill-text-muted/90 text-[11.5px] font-medium tabular-nums"
                                            >
                                                {aim.short}
                                            </text>
                                        )}
                                    </g>
                                )}
                            </g>
                            <text
                                x={0}
                                y={floor + 18}
                                textAnchor="middle"
                                className={cn(
                                    'text-[11.5px] tabular-nums transition-colors duration-200',
                                    isCurrent
                                        ? 'fill-accent font-semibold'
                                        : isHovered
                                          ? 'fill-text font-medium'
                                          : 'fill-text-muted',
                                )}
                            >
                                {point.label}
                            </text>
                        </g>
                    );
                })}
                {currentMark && (
                    <circle
                        cx={0}
                        cy={VIEW.height - 5}
                        r={2}
                        style={{ transform: `translateX(${currentMark.x}px)` }}
                        className="trend-dot fill-accent"
                        data-current-dot={true}
                    />
                )}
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
                                <th
                                    scope="row"
                                    aria-current={hasCurrent && point.key === currentKey ? 'true' : undefined}
                                >
                                    {point.label}
                                </th>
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
