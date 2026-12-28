import { useId } from 'react';

import { cn } from '@/lib/cn';

const WIDTH = 120;
const HEIGHT = 40;
const EDGE = 4;

const WEIGHTS = [1, 2, 3, 2, 1];

/**
 * Each value blended with the two on either side, the nearer the heavier, so a count that changed
 * once slopes instead of dropping. Past an end, the end's own value stands in.
 */
function blended(values: number[]) {
    const last = values.length - 1;

    return values.map(
        (_, index) =>
            WEIGHTS.reduce(
                (sum, weight, place) => sum + weight * values[Math.min(last, Math.max(0, index + place - 2))],
                0,
            ) / 9,
    );
}

/** One flowing curve through the points: at each, it heads from the point before towards the one after. */
function smooth(points: { x: number; y: number }[]) {
    const last = points.length - 1;
    const at = (x: number, y: number) => `${x.toFixed(1)} ${y.toFixed(1)}`;
    const heading = (index: number) => {
        const before = points[Math.max(0, index - 1)];
        const after = points[Math.min(last, index + 1)];

        return { x: (after.x - before.x) / 6, y: (after.y - before.y) / 6 };
    };

    return points
        .map(({ x, y }, index) => {
            if (index === 0) {
                return `M${at(x, y)}`;
            }

            const from = points[index - 1];
            const leave = heading(index - 1);
            const arrive = heading(index);

            return `C${at(from.x + leave.x, from.y + leave.y)} ${at(x - arrive.x, y - arrive.y)} ${at(x, y)}`;
        })
        .join(' ');
}

/**
 * HOME-B20: the trend of a count over time, in the colour of `--tone`, with a dot on today.
 * It repeats no figure, so it is hidden from screen readers; the caller states the count. Time runs in
 * the reading direction. A count that never changed is a plain level line, and one
 * that was zero throughout draws nothing.
 */
export function Sparkline({ values, className }: { values: number[]; className?: string }) {
    const id = useId();
    const trend = blended(values);
    const most = Math.max(...trend);

    if (values.length < 2 || most <= 0) {
        return null;
    }

    const level = values.every((value) => value === values[0]);
    const points = trend.map((value, index) => ({
        x: (index * (WIDTH - EDGE)) / (values.length - 1),
        y: level ? HEIGHT / 2 : HEIGHT - EDGE - (value / most) * (HEIGHT - 2 * EDGE),
    }));
    const line = smooth(points);
    const now = points[points.length - 1];

    return (
        <svg
            viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
            className={cn('sparkline overflow-visible text-[var(--tone)] rtl:-scale-x-100', className)}
            aria-hidden
        >
            <defs>
                <linearGradient id={id} x2="0" y2="1">
                    <stop stopColor="currentColor" stopOpacity=".28" />
                    <stop offset="1" stopColor="currentColor" stopOpacity="0" />
                </linearGradient>
            </defs>
            {!level && <path d={`${line} V${HEIGHT} H0 Z`} fill={`url(#${id})`} />}
            <path
                d={line}
                fill="none"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinejoin="round"
                strokeLinecap="round"
            />
            <circle cx={now.x} cy={now.y} r="3" fill="currentColor" />
        </svg>
    );
}
