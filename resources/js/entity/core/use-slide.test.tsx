import { cleanup, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { useSlide } from './use-slide';

// A two-column grid, 100 px a cell: each id's place comes from where it stands in the order.
const CELL = 100;
let order: string[] = [];
const animate = vi.fn();

function Grid({ ids }: { ids: string[] }) {
    const { ref } = useSlide(ids);

    return (
        <ul>
            {ids.map((id) => (
                <li key={id} data-id={id} ref={ref(id)} />
            ))}
        </ul>
    );
}

const box = (left: number, top: number) => ({ left, top, width: CELL, height: CELL }) as DOMRect;

beforeEach(() => {
    animate.mockReset();
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
        const at = order.indexOf(this.dataset.id ?? '');

        return at < 0 ? box(0, 0) : box((at % 2) * CELL, Math.floor(at / 2) * CELL);
    });
    HTMLElement.prototype.animate = animate as unknown as HTMLElement['animate'];
    window.matchMedia = vi.fn().mockReturnValue({ matches: false }) as unknown as typeof window.matchMedia;
});

afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
});

const show = (ids: string[], view?: ReturnType<typeof render>) => {
    order = ids;

    return view ? (view.rerender(<Grid ids={ids} />), view) : render(<Grid ids={ids} />);
};

const slides = () => animate.mock.calls.map(([frames]) => (frames as Keyframe[])[0]?.transform);

describe('useSlide', () => {
    it('KPIS-B27: two tiles that swap across a row of the grid slide on both axes', () => {
        const view = show(['a', 'b', 'c']);

        // b (row 0, column 1) and c (row 1, column 0) change places.
        show(['a', 'c', 'b'], view);

        expect(slides()).toHaveLength(2);
        expect(slides()).toEqual(expect.arrayContaining(['translate(-100px, 100px)', 'translate(100px, -100px)']));
    });

    it('KPIS-B27: an undo is a move like any other and slides back', () => {
        const view = show(['a', 'b']);

        show(['b', 'a'], view);
        show(['a', 'b'], view);

        expect(slides()).toHaveLength(4);
    });

    it('KPIS-B27: with reduced motion the tiles change places without a slide', () => {
        window.matchMedia = vi.fn().mockReturnValue({ matches: true }) as unknown as typeof window.matchMedia;
        const view = show(['a', 'b']);

        show(['b', 'a'], view);

        expect(animate).not.toHaveBeenCalled();
    });

    it('a change of which tiles are shown is not a move', () => {
        const view = show(['a', 'b', 'c']);

        show(['c', 'b'], view);

        expect(animate).not.toHaveBeenCalled();
    });
});
