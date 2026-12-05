import { act, renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vite-plus/test';

import { useFocus } from './useFocus';

const router = vi.hoisted(() => ({ replace: vi.fn<() => void>() }));

vi.mock('@inertiajs/react', () => ({
    router,
    usePage: () => ({ url: '/notes?panel=abc&focus=content' }),
}));

describe('useFocus', () => {
    it('EP-B44: reads the address once, and writes it without a visit that could undo a save', () => {
        window.history.replaceState(
            { page: { url: '/notes?panel=abc&focus=content', props: { kept: 1 } } },
            '',
            '/notes?panel=abc&focus=content',
        );

        const { result } = renderHook(() => useFocus('content'));

        expect(result.current[0]).toBe(true);

        act(() => result.current[1](false));

        expect(result.current[0]).toBe(false);
        expect(window.location.search).toBe('?panel=abc');
        // Back puts the stored page on screen again: it must not say the view is still open.
        expect(window.history.state).toEqual({ page: { url: '/notes?panel=abc', props: { kept: 1 } } });
        expect(router.replace).not.toHaveBeenCalled();

        act(() => result.current[1](true));

        expect(window.location.search).toBe('?panel=abc&focus=content');
    });
});
