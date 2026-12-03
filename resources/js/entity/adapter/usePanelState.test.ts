import { act, renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { usePanelState } from './usePanelState';

type Visit = {
    onStart: () => void;
    onFinish: () => void;
    onHttpException: () => boolean;
    onNetworkError: () => boolean;
};

const inertia = vi.hoisted(() => ({
    get: vi.fn<(url: string, data: object, options: Visit) => void>(),
    url: '/tasks?view=all',
}));

vi.mock('@inertiajs/react', () => ({
    router: { get: inertia.get },
    usePage: () => ({ url: inertia.url }),
}));

const visit = () => inertia.get.mock.lastCall?.[2] as Visit;

beforeEach(() => inertia.get.mockReset());

describe('usePanelState', () => {
    it('EP-B16: a record that does not arrive stays asked for, and Retry asks again', () => {
        const { result } = renderHook(() => usePanelState('detail'));

        act(() => result.current.open('abc'));
        act(() => visit().onStart());

        expect(result.current.loading).toBe(true);
        expect(result.current.retry).toBeNull();

        // Handled in the panel, so Inertia shows no dialog of its own.
        act(() => expect(visit().onNetworkError()).toBe(false));
        act(() => visit().onFinish());

        expect(result.current.state).toEqual({ panel: 'abc', creating: false });
        expect(result.current.loading).toBe(false);

        act(() => result.current.retry?.());

        expect(inertia.get).toHaveBeenCalledTimes(2);
        expect(inertia.get.mock.lastCall?.[0]).toBe('/tasks?view=all&panel=abc');

        act(() => visit().onStart());
        act(() => visit().onFinish());

        expect(result.current.retry).toBeNull();
    });

    it('EP-B16: closing a record that never arrived leaves the address alone', () => {
        const back = vi.spyOn(window.history, 'back').mockImplementation(() => {});
        const { result } = renderHook(() => usePanelState('detail'));

        act(() => result.current.open('abc'));
        act(() => visit().onStart());
        act(() => void visit().onHttpException());
        act(() => visit().onFinish());
        act(() => result.current.close());

        expect(result.current.state).toEqual({ panel: null, creating: false });
        expect(inertia.get).toHaveBeenCalledOnce();
        expect(back).not.toHaveBeenCalled();

        back.mockRestore();
    });
});
