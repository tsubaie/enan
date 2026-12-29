/** A corner of the page, by the reading direction: the side menu is always at the start. */
export type Corner = `${'top' | 'bottom'}-${'start' | 'end'}`;

const CORNERS: Corner[] = ['top-start', 'top-end', 'bottom-start', 'bottom-end'];
const KEY = 'enan.assistant.corner';

type Point = { x: number; y: number };
type Box = { left: number; top: number; width: number; height: number };

/** ASST-B16: the corner nearest to a point on the screen. */
export function nearestCorner({ x, y }: Point, box: Box, rtl: boolean): Corner {
    const left = x < box.left + box.width / 2;

    return `${y < box.top + box.height / 2 ? 'top' : 'bottom'}-${left === rtl ? 'end' : 'start'}`;
}

/** The corner an arrow key leads to, or nothing for another key. */
export function cornerByKey(corner: Corner, key: string, rtl: boolean): Corner | null {
    const [block, side] = corner.split('-') as ['top' | 'bottom', 'start' | 'end'];
    if (key === 'ArrowUp') return `top-${side}`;
    if (key === 'ArrowDown') return `bottom-${side}`;
    if (key === 'ArrowLeft') return `${block}-${rtl ? 'end' : 'start'}`;
    if (key === 'ArrowRight') return `${block}-${rtl ? 'start' : 'end'}`;

    return null;
}

// This browser remembers the corner. Where storage is blocked, it lasts until a reload.
export function readCorner(): Corner {
    try {
        const saved = localStorage.getItem(KEY) as Corner;

        return CORNERS.includes(saved) ? saved : 'bottom-end';
    } catch {
        return 'bottom-end';
    }
}

export function rememberCorner(corner: Corner) {
    try {
        localStorage.setItem(KEY, corner);
    } catch {
        // The button still moves; only the memory of it is lost.
    }
}
