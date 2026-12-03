import { renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vite-plus/test';

import { useNeighbours } from './useNeighbours';

const rows = (...ids: string[]) => ids.map((id) => ({ id }));

function scroll(more: boolean) {
    return {
        current: {
            hasNext: () => more,
            hasPrevious: () => false,
            fetchNext: vi.fn<() => void>(),
            fetchPrevious: vi.fn<() => void>(),
        },
    };
}

describe('useNeighbours', () => {
    it('steps to the record after or before the open one', () => {
        const open = vi.fn<(id: string) => void>();
        const { result } = renderHook(() => useNeighbours(rows('a', 'b', 'c'), 'b', open, scroll(false)));

        result.current(1);
        result.current(-1);

        expect(open.mock.calls).toEqual([['c'], ['a']]);
    });

    it('EP-B13: at the end of the loaded rows it loads more first, then steps', () => {
        const open = vi.fn<(id: string) => void>();
        const pager = scroll(true);
        const { result, rerender } = renderHook(({ items }) => useNeighbours(items, 'b', open, pager), {
            initialProps: { items: rows('a', 'b') },
        });

        result.current(1);

        expect(pager.current.fetchNext).toHaveBeenCalledOnce();
        expect(open).not.toHaveBeenCalled();

        rerender({ items: rows('a', 'b', 'c') });
        expect(open).toHaveBeenCalledExactlyOnceWith('c');
    });

    it('does nothing at the last record of a list with no more rows', () => {
        const open = vi.fn<(id: string) => void>();
        const pager = scroll(false);
        const { result } = renderHook(() => useNeighbours(rows('a', 'b'), 'b', open, pager));

        result.current(1);

        expect(pager.current.fetchNext).not.toHaveBeenCalled();
        expect(open).not.toHaveBeenCalled();
    });
});
