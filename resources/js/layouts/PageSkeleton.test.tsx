import { act, cleanup, render, renderHook, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { PageSkeleton, shapeOf, useArriving } from './PageSkeleton';

type Visit = { method: string; only: string[]; url: URL };
type Handler = (event: { detail: { visit: Visit } }) => void;

const handlers = vi.hoisted(() => new Map<string, Handler>());

vi.mock('@inertiajs/react', () => ({
    router: {
        on: (name: string, handler: Handler) => {
            handlers.set(name, handler);

            return () => handlers.delete(name);
        },
    },
}));

const visit = (path: string, extra: Partial<Visit> = {}): Visit => ({
    method: 'get',
    only: [],
    url: new URL(path, 'http://localhost'),
    ...extra,
});
const fire = (name: 'start' | 'finish', of: Visit) => act(() => handlers.get(name)?.({ detail: { visit: of } }));

beforeEach(() => {
    vi.useFakeTimers();
    window.history.replaceState(null, '', '/tasks');
});

afterEach(() => {
    cleanup();
    vi.useRealTimers();
});

describe('shapeOf', () => {
    it('EP-B56: each page of the shell has the shape of its layout', () => {
        expect(shapeOf('/')).toBe('home');
        expect(shapeOf('/committees')).toBe('list');
        expect(shapeOf('/notifications')).toBe('feed');
        expect(shapeOf('/account')).toBe('cards');
        expect(shapeOf('/admin/users')).toBe('admin');
        expect(shapeOf('/login')).toBeNull();
    });
});

describe('useArriving', () => {
    it('EP-B56: a page that takes a moment shows its shape until it arrives', () => {
        const view = renderHook(() => useArriving());
        const going = visit('/admin/users');

        fire('start', going);
        expect(view.result.current).toBeNull();

        act(() => {
            vi.advanceTimersByTime(150);
        });
        expect(view.result.current).toBe('admin');

        // A poll finishing beside the visit leaves the placeholder where it is.
        fire('finish', visit('/tasks', { only: ['nav'] }));
        expect(view.result.current).toBe('admin');

        fire('finish', going);
        expect(view.result.current).toBeNull();
    });

    it('EP-B56: a quick page never flashes a placeholder', () => {
        const view = renderHook(() => useArriving());
        const going = visit('/');

        fire('start', going);
        act(() => {
            vi.advanceTimersByTime(100);
        });
        fire('finish', going);
        act(() => {
            vi.advanceTimersByTime(200);
        });

        expect(view.result.current).toBeNull();
    });

    it('EP-B56: a filter, a partial reload or a write keeps its own page', () => {
        const view = renderHook(() => useArriving());

        fire('start', visit('/tasks?view=today'));
        fire('start', visit('/', { only: ['home'] }));
        fire('start', visit('/notes', { method: 'post' }));
        act(() => {
            vi.advanceTimersByTime(200);
        });

        expect(view.result.current).toBeNull();
    });
});

describe('PageSkeleton', () => {
    it('EP-B56: a screen reader hears "Loading" once, not the shapes', () => {
        render(<PageSkeleton shape="home" label="Loading" />);

        expect(screen.getAllByRole('status')).toHaveLength(1);
        expect(screen.getByRole('status').textContent).toBe('Loading');
    });

    it('EP-B56: list and admin skeletons apply flex layout directly to the visual wrapper so mobile fills full width', () => {
        for (const shape of ['list', 'admin'] as const) {
            const { unmount } = render(<PageSkeleton shape={shape} label="Loading" />);
            const status = screen.getByRole('status');
            const visual = status.querySelector('[aria-hidden="true"]');

            expect(status.className).toContain('w-full');
            expect(status.className).not.toContain('flex');
            expect(visual?.className).toContain('flex');
            expect(visual?.children.length).toBe(2);

            unmount();
        }
    });
});
