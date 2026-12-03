import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vite-plus/test';

import { ranged, toggled, useSelection } from './use-selection';

const ids = ['a', 'b', 'c', 'd'];

describe('selection', () => {
    it('toggles a row in and out, or to the state it is told', () => {
        expect(toggled(['a'], 'b')).toEqual(['a', 'b']);
        expect(toggled(['a', 'b'], 'a')).toEqual(['b']);
        expect(toggled(['a'], 'a', true)).toEqual(['a']);
    });

    it('a range runs in list order whichever end it starts from', () => {
        expect(ranged(ids, 'c', 'a')).toEqual(['a', 'b', 'c']);
        expect(ranged(ids, 'b', 'b')).toEqual(['b']);
        expect(ranged(ids, 'x', 'b')).toEqual([]);
    });

    it('EP-B06: Shift extends from where it began', () => {
        const { result } = renderHook(() => useSelection(ids));

        act(() => result.current.extend('b', 'c'));
        act(() => result.current.extend('c', 'd'));

        expect(result.current.selected).toEqual(['b', 'c', 'd']);
        expect(result.current.selecting).toBe(true);
    });

    it('a row that leaves the list leaves the selection', () => {
        const { result, rerender } = renderHook(({ rows }) => useSelection(rows), { initialProps: { rows: ids } });

        act(() => result.current.toggle('a'));
        act(() => result.current.toggle('b'));
        rerender({ rows: ['b', 'c'] });

        expect(result.current.selected).toEqual(['b']);

        act(() => result.current.clear());
        expect(result.current.selecting).toBe(false);
    });
});
