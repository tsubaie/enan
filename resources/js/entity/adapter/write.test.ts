import { afterEach, expect, it, vi } from 'vite-plus/test';

import { write } from './write';

type Visit = { onFinish: () => void; onSuccess: (page: { props: Record<string, unknown> }) => void };
type Listener = (event: { detail: { versionChange: boolean } }) => void;

const router = vi.hoisted(() => ({
    visit: vi.fn<(url: string, options: Visit) => void>(),
    on: vi.fn<(name: string, listener: Listener) => () => void>(),
}));

vi.mock('@inertiajs/react', () => ({ router }));

afterEach(() => vi.unstubAllGlobals());

it('a save that comes back to a newer version of the app loads the page again, and only then', () => {
    const reload = vi.fn<() => void>();
    const stop = vi.fn<() => void>();

    vi.stubGlobal('location', { origin: window.location.origin, pathname: '/notes', search: '', reload });
    router.on.mockReturnValue(stop);

    void write('patch', '/notes/a', {}, ['detail']);

    const listener = router.on.mock.calls[0]![1];

    expect(router.on.mock.calls[0]![0]).toBe('location');

    // Leaving for another site is not a new version.
    listener({ detail: { versionChange: false } });
    expect(reload).not.toHaveBeenCalled();

    listener({ detail: { versionChange: true } });
    expect(reload).toHaveBeenCalledOnce();

    // The listener goes when the request ends.
    router.visit.mock.calls[0]![1].onFinish();
    expect(stop).toHaveBeenCalledOnce();
});
