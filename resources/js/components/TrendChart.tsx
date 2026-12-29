import { TrendingDown } from 'lucide-react';
import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';

import { cn } from '@/lib/cn';

import type { Tone } from './Meter';

const barColor: Record<Tone, string> = {
    positive: 'var(--chart-good)',
    caution: 'var(--chart-warn)',
    negative: 'var(--chart-bad)',
    neutral: 'var(--color-text-muted)',
};

const gapInk: Record<Tone, string> = {
    positive: 'text-status-good-ink',
    caution: 'text-status-warn-ink',
    negative: 'text-status-bad-ink',
    neutral: 'text-text',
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
    labels: {
        period: string;
        value: string;
        target: string;
        noTarget: string;
        gap: string;
        gapShare: string;
        lowerIsBetter: string;
        caption: string;
    };
    format: (value: number) => string;
    /** Shorter form for labels drawn inside/beside bars; the callout and the table always use `format`. */
    formatCompact?: (value: number) => string;
    /** The measure is better the lower it is, so a reading over its target is behind it. */
    lowerIsBetter?: boolean;
    /** How far a reading is ahead of its target or, below zero, behind it, as a share of the target. */
    formatGap: (ratio: number) => string;
    /** The same distance as an amount in the measure's unit, with its sign. */
    formatDifference: (amount: number) => string;
    /** The periods run from the right, the way the page is read. */
    rtl?: boolean;
    /** Highlights the active/current period column while gently softening historical bars. */
    currentKey?: string;
};

const VIEW = { height: 210, top: 36, bottom: 50, side: 14 };
/** A bar is a slim capsule, standing just clear of the baseline. */
const BAR = { width: 38, lift: 4 };
/** The radius of a target's dot on the line. */
const DOT = 4;
// The drawing is this tall on the page (`h-56`), so a unit of the view box is this many pixels.
const SCALE = 224 / VIEW.height;
/** The width of a period, the same however many there are, so adding one never moves the bars closer or apart. */
const SLOT = 100;
const USUAL_FIT = 5;
const GRID_STEPS = [0.25, 0.5, 0.75];
// About what one character of a figure takes at this size: enough to size the bubble around it.
const CHARACTER = 6.8;
// KPIS-B05: compare readings on one scale. The targets are one line over the bars.
export function TrendChart({
    series,
    labels,
    format,
    formatCompact,
    formatGap,
    formatDifference,
    lowerIsBetter = false,
    rtl = false,
    currentKey,
}: Props) {
    const fillId = useId();
    const [pointed, setPointed] = useState<Called | null>(null);
    const [pinned, setPinned] = useState<Called | null>(null);
    const called = pointed ?? pinned;
    const active = called?.key ?? null;
    const frame = useRef<HTMLDivElement>(null);
    const box = useRef<HTMLDivElement>(null);
    const [boxWidth, setBoxWidth] = useState(0);
    const compact = formatCompact ?? format;
    const hasTarget = series.some((point) => point.target !== null);
    const hasCurrent = currentKey !== undefined && series.some((point) => point.key === currentKey);
    const top =
        Math.max(1, ...series.map((point) => Math.max(Math.abs(point.value ?? 0), Math.abs(point.target ?? 0)))) * 1.05;
    const viewWidth = series.length * SLOT + VIEW.side * 2;
    // Until the box is measured, a usual panel's worth of periods is taken to fit.
    const scrolls = boxWidth === 0 ? series.length > USUAL_FIT : viewWidth * SCALE > boxWidth + 1;
    const floor = VIEW.height - VIEW.bottom;
    const plotHeight = floor - VIEW.top;
    const plotStart = VIEW.side;
    const plotEnd = viewWidth - VIEW.side;
    const centre = (index: number) => plotStart + SLOT * ((rtl ? series.length - 1 - index : index) + 0.5);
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
            aim:
                point.target === null
                    ? null
                    : { y: floor - height(point.target), text: format(point.target), short: compact(point.target) },
        };
    });
    const hovered = marks.find((mark) => mark.point.key === active);
    const ahead = hovered ? aheadOf(hovered.point, lowerIsBetter) : null;
    const currentMark = hasCurrent ? marks.find((mark) => mark.point.key === currentKey) : undefined;
    const aimAt = scrolls ? (currentMark ?? marks.at(-1))?.x : undefined;
    const settled = useRef(false);

    // A callout pinned by a press stays until the next press anywhere else.
    useEffect(() => {
        if (!pinned) {
            return;
        }

        const away = (event: PointerEvent) => {
            if (!(event.target as Element).closest?.('.trend-col')) {
                setPinned(null);
            }
        };

        document.addEventListener('pointerdown', away);

        return () => document.removeEventListener('pointerdown', away);
    }, [pinned]);

    /** Where a period's callout stands: over its figure, kept inside the chart's own width. */
    const callFrom = (key: string, column: Element, over: number): Called => {
        const bounds = frame.current?.getBoundingClientRect();
        const place = column.getBoundingClientRect();
        const middle = place.left + place.width / 2 - (bounds?.left ?? 0);
        const room = CALLOUT / 2;
        const left = Math.min(Math.max(middle, room), Math.max((bounds?.width ?? 0) - room, room));

        return { key, left, top: over * SCALE, tip: middle - left };
    };

    useLayoutEffect(() => {
        const element = box.current;

        if (!element || typeof ResizeObserver === 'undefined') {
            return;
        }

        const measure = () => setBoxWidth(element.clientWidth);
        const watch = new ResizeObserver(measure);

        measure();
        watch.observe(element);

        return () => watch.disconnect();
    }, []);

    // The period being read is brought to the middle: at once when the record opens, and gliding after that.
    useEffect(() => {
        const element = box.current;

        if (!element || aimAt === undefined || boxWidth === 0) {
            return;
        }

        const still = !settled.current || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

        element.scrollTo({ left: aimAt * SCALE - boxWidth / 2, behavior: still ? 'auto' : 'smooth' });
        settled.current = true;
    }, [aimAt, boxWidth]);

    return (
        <figure className="m-0 grid min-w-0 grid-cols-[minmax(0,1fr)] gap-1">
            {lowerIsBetter && (
                <Polarity
                    label={labels.lowerIsBetter}
                    className="justify-self-start rounded-full bg-text/[0.06] px-2.5 py-1"
                />
            )}
            {/* The drawing places its own periods for the reading direction, so its box always scrolls from the left. */}
            <div ref={frame} className="relative min-w-0">
                <div
                    ref={box}
                    onScroll={() => {
                        setPointed(null);
                        setPinned(null);
                    }}
                    dir="ltr"
                    // The slider under it is the keyboard's way in, so the box is not a second stop.
                    tabIndex={scrolls ? -1 : undefined}
                    className="trend-scroll min-w-0 overflow-x-auto overflow-y-hidden outline-none"
                >
                    <svg
                        viewBox={`0 0 ${viewWidth} ${VIEW.height}`}
                        aria-hidden={true}
                        className="trend-chart mx-auto h-56 max-w-none select-none"
                        style={{ width: viewWidth * SCALE }}
                        onPointerLeave={() => setPointed(null)}
                    >
                        <defs>
                            {Object.entries(barColor).map(([tone, color]) => (
                                <linearGradient key={tone} id={`${fillId}-${tone}`} x2="0" y2="1">
                                    {/* Lighter at the top, as the bar of today is in Home's week (HOME-B14). */}
                                    <stop style={{ stopColor: `oklch(from ${color} calc(l + 0.1) calc(c * 1.1) h)` }} />
                                    <stop offset="1" style={{ stopColor: color }} />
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
                                    className="stroke-text/[0.035]"
                                />
                            );
                        })}
                        <line x1={plotStart} x2={plotEnd} y1={floor} y2={floor} className="stroke-border/60" />
                        {marks.map(({ point, x, tall, aim }) => {
                            const isCurrent = hasCurrent && point.key === currentKey;
                            const isHovered = active === point.key;
                            const muted = hasCurrent && !isCurrent && !isHovered;
                            const barTop = floor - tall;
                            // The callout stands clear of the bar's figure and its target's dot.
                            const calloutAt =
                                Math.min(barTop - (isCurrent ? 30 : 18), aim === null ? barTop : aim.y - DOT) - 10;
                            const unmeasured = aim === null && point.value !== null;

                            return (
                                <g
                                    key={point.key}
                                    style={{ transform: `translateX(${x}px)` }}
                                    className="trend-col trend-col-enter cursor-pointer"
                                    data-x={x}
                                    data-current={isCurrent || undefined}
                                    // A finger has no hover: a tap is the press below, which a second tap takes back.
                                    onPointerEnter={(event) => {
                                        if (event.pointerType !== 'touch') {
                                            setPointed(callFrom(point.key, event.currentTarget, calloutAt));
                                        }
                                    }}
                                    onClick={(event) => {
                                        const next = callFrom(point.key, event.currentTarget, calloutAt);

                                        setPinned((before) => (before?.key === point.key ? null : next));
                                    }}
                                >
                                    {/* Transparent column hit zone so hovering anywhere in the period focuses it smoothly. */}
                                    <rect
                                        x={-SLOT / 2}
                                        y={0}
                                        width={SLOT}
                                        height={VIEW.height}
                                        className="fill-transparent"
                                    />
                                    {point.value !== null && tall > 0 && (
                                        <g
                                            className={cn(
                                                hasCurrent && 'transition-opacity duration-200',
                                                muted && 'opacity-70',
                                            )}
                                            data-dimmed={muted || undefined}
                                        >
                                            <path
                                                d={capsule(-BAR.width / 2, barTop, BAR.width, tall)}
                                                // A reading with no target has nothing to be judged by, so its bar takes no color.
                                                className={
                                                    unmeasured ? 'fill-text-muted/20 stroke-text-muted/30' : undefined
                                                }
                                                fill={
                                                    unmeasured
                                                        ? undefined
                                                        : `url(#${fillId}-${point.tone ?? 'neutral'})`
                                                }
                                                data-unmeasured={unmeasured || undefined}
                                                data-bar={true}
                                            />
                                        </g>
                                    )}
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
                                    {(aim !== null || unmeasured) && (
                                        <text
                                            x={0}
                                            y={floor + 34}
                                            direction={rtl ? 'rtl' : 'ltr'}
                                            textAnchor="middle"
                                            className="fill-text-muted text-[11px] tabular-nums"
                                            data-target={aim !== null || undefined}
                                        >
                                            {aim === null ? labels.noTarget : `${labels.target} ${aim.short}`}
                                        </text>
                                    )}
                                </g>
                            );
                        })}
                        {/* The targets as one line over the bars, so the distance from each reading is seen. A period
                        with no target breaks it. */}
                        <g className="pointer-events-none" data-target-line={true}>
                            {targetRuns(marks.map((mark) => (mark.aim ? { x: mark.x, y: mark.aim.y } : null))).map(
                                (run) => (
                                    <g key={run[0]?.x}>
                                        {run.length > 1 && (
                                            <>
                                                <path
                                                    d={smooth(run)}
                                                    fill="none"
                                                    strokeWidth={5}
                                                    className="stroke-surface/60"
                                                />
                                                <path
                                                    d={smooth(run)}
                                                    fill="none"
                                                    strokeWidth={2}
                                                    strokeLinecap="round"
                                                    className="stroke-chart-target"
                                                />
                                            </>
                                        )}
                                        {run.map((at) => (
                                            <circle
                                                key={at.x}
                                                cx={at.x}
                                                cy={at.y}
                                                r={DOT}
                                                strokeWidth={2}
                                                className="fill-chart-target stroke-surface"
                                                data-target-dot={true}
                                            />
                                        ))}
                                    </g>
                                ),
                            )}
                        </g>
                        {/* A figure belongs to its bar, so it stands on it even where that covers the line. */}
                        <g className="pointer-events-none">
                            {marks.map(
                                ({ point, x, tall, readingShort }) =>
                                    readingShort !== null && (
                                        <Reading
                                            key={point.key}
                                            text={readingShort}
                                            x={x}
                                            y={floor - tall}
                                            raised={hasCurrent && point.key === currentKey}
                                        />
                                    ),
                            )}
                        </g>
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
                </div>
                {hovered && called && (
                    <Callout
                        at={called}
                        title={hovered.point.label}
                        rtl={rtl}
                        rows={[
                            { name: labels.value, figure: hovered.reading ?? '—' },
                            { name: labels.target, figure: hovered.aim?.text ?? labels.noTarget },
                            ...(ahead === null
                                ? []
                                : [
                                      {
                                          name: labels.gap,
                                          figure: formatDifference(ahead.amount),
                                          ink: gapInk[hovered.point.tone ?? 'neutral'],
                                      },
                                      ...(ahead.share === null
                                          ? []
                                          : [
                                                {
                                                    name: labels.gapShare,
                                                    figure: formatGap(ahead.share),
                                                    ink: gapInk[hovered.point.tone ?? 'neutral'],
                                                },
                                            ]),
                                  ]),
                        ]}
                    />
                )}
            </div>
            {(hasTarget || lowerIsBetter) && (
                <figcaption
                    aria-hidden={true}
                    className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1 text-xs text-text-muted"
                >
                    {hasTarget && (
                        <span className="inline-flex items-center gap-1.5">
                            <svg viewBox="0 0 18 8" className="h-2 w-4.5">
                                <path
                                    d="M1 4H17"
                                    strokeWidth={2}
                                    strokeLinecap="round"
                                    className="stroke-chart-target"
                                />
                                <circle cx={9} cy={4} r={3} className="fill-chart-target" />
                            </svg>
                            {labels.target}
                        </span>
                    )}
                    {lowerIsBetter && <Polarity label={labels.lowerIsBetter} />}
                </figcaption>
            )}
            {scrolls && <Slider box={box} label={labels.caption} />}
            {/* The same figures as a table, for a reader who is not shown the drawing. */}
            <div className="sr-only">
                <table>
                    <caption>{labels.caption}</caption>
                    <thead>
                        <tr>
                            <th scope="col">{labels.period}</th>
                            <th scope="col">{labels.value}</th>
                            {hasTarget && (
                                <>
                                    <th scope="col">{labels.target}</th>
                                    <th scope="col">{labels.gap}</th>
                                    <th scope="col">{labels.gapShare}</th>
                                </>
                            )}
                        </tr>
                    </thead>
                    <tbody>
                        {series.map((point) => {
                            const gap = aheadOf(point, lowerIsBetter);

                            return (
                                <tr key={point.key}>
                                    <th
                                        scope="row"
                                        aria-current={hasCurrent && point.key === currentKey ? 'true' : undefined}
                                    >
                                        {point.label}
                                    </th>
                                    <td>{point.value === null ? '' : format(point.value)}</td>
                                    {hasTarget && (
                                        <>
                                            <td>{point.target === null ? labels.noTarget : format(point.target)}</td>
                                            <td>{gap && formatDifference(gap.amount)}</td>
                                            <td>{gap?.share != null && formatGap(gap.share)}</td>
                                        </>
                                    )}
                                </tr>
                            );
                        })}
                    </tbody>
                </table>
            </div>
        </figure>
    );
}

type At = { x: number; y: number };

/** The targets split where a period has none. */
function targetRuns(points: (At | null)[]): At[][] {
    const runs: At[][] = [[]];

    for (const point of points) {
        if (point) {
            runs.at(-1)?.push(point);
        } else {
            runs.push([]);
        }
    }

    return runs.filter((run) => run.length > 0);
}

/** A curve that is level at every point, so it never rises above or dips below the targets it joins. */
function smooth(points: At[]): string {
    return points
        .map((point, index) => {
            const from = points[index - 1];

            if (!from) {
                return `M ${point.x} ${point.y}`;
            }

            const middle = (from.x + point.x) / 2;

            return `C ${middle} ${from.y} ${middle} ${point.y} ${point.x} ${point.y}`;
        })
        .join(' ');
}

type Called = { key: string; left: number; top: number; tip: number };

/** The callout's width. */
const CALLOUT = 244;

/** How far a reading is ahead of its target: the amount, and its share of a target above zero. */
function aheadOf(
    { value, target }: TrendPoint,
    lowerIsBetter: boolean,
): { amount: number; share: number | null } | null {
    if (value === null || target === null) {
        return null;
    }

    // Figures are kept to four places, and subtracting must not invent more.
    const amount = Number((lowerIsBetter ? target - value : value - target).toFixed(4));

    return { amount, share: target > 0 ? amount / target : null };
}

/** Says that a measure is meant to go down, where a taller bar would read as better. */
export function Polarity({ label, className }: { label: string; className?: string }) {
    return (
        <span className={cn('inline-flex items-center gap-1.5 text-xs whitespace-nowrap text-text-muted', className)}>
            <TrendingDown className="size-3.5 shrink-0" aria-hidden={true} />
            {label}
        </span>
    );
}

type Row = { name: string; figure: string; ink?: string };

/** A period's figures in full, over its bar. The table under the chart says the same to a screen reader. */
function Callout({ at, title, rows, rtl }: { at: Called; title: string; rows: Row[]; rtl: boolean }) {
    return (
        <div
            aria-hidden={true}
            dir={rtl ? 'rtl' : 'ltr'}
            data-callout={true}
            style={{ left: at.left, top: at.top, width: CALLOUT }}
            className="trend-callout pointer-events-none absolute z-20 grid gap-2 rounded-2xl px-3.5 py-3 text-xs text-text"
        >
            <span className="text-[0.8125rem] font-semibold">{title}</span>
            <dl className="m-0 grid gap-1.5">
                {rows.map(({ name, figure, ink }) => (
                    <div key={name} className="flex items-baseline justify-between gap-3">
                        <dt className="text-text-muted">{name}</dt>
                        <dd className={cn('m-0 font-medium whitespace-nowrap tabular-nums', ink)}>{figure}</dd>
                    </div>
                ))}
            </dl>
            <span className="trend-callout-tip" style={{ left: `calc(50% + ${at.tip}px)` }} />
        </div>
    );
}

/** A bar rounded at both ends; one shorter than it is wide lies as a flat capsule. */
function capsule(x: number, top: number, width: number, tall: number): string {
    const height = Math.max(tall - BAR.lift, 3);
    const r = Math.min(width, height) / 2;
    const corner = (toX: number, toY: number) => `A ${r} ${r} 0 0 1 ${toX} ${toY}`;

    return [
        `M ${x} ${top + r}`,
        corner(x + r, top),
        `H ${x + width - r}`,
        corner(x + width, top + r),
        `V ${top + height - r}`,
        corner(x + width - r, top + height),
        `H ${x + r}`,
        corner(x, top + height - r),
        'Z',
    ].join(' ');
}

/** A bar's figure stands on it; the period being read carries its own in a bubble, as Home's week does. */
function Reading({ text, x, y, raised }: { text: string; x: number; y: number; raised: boolean }) {
    // Arabic wraps a percentage in unseen direction marks, which take no room.
    const half = (text.replace(/[\u200e\u200f\u061c\u2066-\u2069]/g, '').length * CHARACTER + 16) / 2;

    return (
        <>
            {raised && (
                <path
                    d={`M ${x - 4.5} ${y - 9} L ${x} ${y - 4} L ${x + 4.5} ${y - 9} H ${x + half - 10} a 10 10 0 0 0 0 -20 H ${x - half + 10} a 10 10 0 0 0 0 20 Z`}
                    className="fill-text"
                />
            )}
            <text
                x={x}
                y={raised ? y - 14.7 : y - 7}
                direction="ltr"
                textAnchor="middle"
                // The ground around the letters keeps them readable over the target line.
                strokeWidth={raised ? 0 : 5}
                strokeLinejoin="round"
                paintOrder="stroke"
                className={cn(
                    'text-[12.5px] font-semibold tabular-nums',
                    raised ? 'fill-bg' : 'fill-text stroke-surface',
                )}
            >
                {text}
            </text>
        </>
    );
}

/** Moves the drawing through its periods, and follows it when it is moved by touch or trackpad. */
function Slider({ box, label }: { box: { current: HTMLElement | null }; label: string }) {
    const [at, setAt] = useState({ left: 0, max: 1, share: 1 });

    useEffect(() => {
        const element = box.current;

        if (!element) {
            return;
        }

        const measure = () =>
            setAt({
                left: element.scrollLeft,
                max: Math.max(1, element.scrollWidth - element.clientWidth),
                share: element.scrollWidth ? element.clientWidth / element.scrollWidth : 1,
            });
        const watch = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);

        measure();
        watch?.observe(element);

        if (element.firstElementChild) {
            watch?.observe(element.firstElementChild);
        }

        element.addEventListener('scroll', measure, { passive: true });

        return () => {
            watch?.disconnect();
            element.removeEventListener('scroll', measure);
        };
    }, [box]);

    return (
        <input
            type="range"
            dir="ltr"
            min={0}
            max={at.max}
            step="any"
            value={at.left}
            aria-label={label}
            className="trend-slider mx-auto mt-1 w-full max-w-56"
            style={{ '--share': `${Math.max(12, at.share * 100)}%` } as CSSProperties}
            onChange={(event) => {
                box.current?.scrollTo({ left: event.target.valueAsNumber });
            }}
        />
    );
}
