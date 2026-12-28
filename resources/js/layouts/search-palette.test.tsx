import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { SearchPaletteProvider, useGlobalSearch, useSearchScope } from './search-palette';

const { visit } = vi.hoisted(() => ({ visit: vi.fn() }));
vi.mock('@inertiajs/react', () => ({
    router: { visit },
}));

vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => true }));

afterEach(() => {
    cleanup();
    visit.mockClear();
});

function ScopedPage({ label }: { label: string }) {
    useSearchScope(label, () => {});
    return <p>{label}</p>;
}

function Launcher() {
    const search = useGlobalSearch();
    return (
        <button type="button" onClick={() => search?.open()}>
            Open search
        </button>
    );
}

describe('SearchPaletteProvider', () => {
    it('SEARCH-B12: keeps context stable so mounting a scoped entity page never loops', () => {
        renderWithMessages(
            <SearchPaletteProvider enabled={true}>
                <ScopedPage label="KPIs" />
            </SearchPaletteProvider>,
        );

        expect(screen.getByText('KPIs')).toBeTruthy();
    });

    it('SEARCH-B08: closing the palette returns focus to what opened it', async () => {
        renderWithMessages(
            <SearchPaletteProvider enabled={true}>
                <Launcher />
            </SearchPaletteProvider>,
        );
        const launcher = screen.getByRole('button', { name: 'Open search' });
        launcher.focus();
        fireEvent.click(launcher);
        const palette = await screen.findByRole('dialog');

        fireEvent.keyDown(palette, { key: 'Escape' });

        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
        await waitFor(() => expect(document.activeElement).toBe(launcher));
    });

    it('SEARCH-B14: fires instant keyword search at 200ms and progressive hybrid search at 500ms when semantic search is enabled', async () => {
        vi.useFakeTimers();
        const fetchMock = vi.fn((url: string) =>
            Promise.resolve({
                ok: true,
                json: () =>
                    Promise.resolve({
                        hits: url.includes('mode=hybrid')
                            ? [
                                  {
                                      module: 'tasks',
                                      id: '11111111-1111-1111-1111-111111111111',
                                      title: 'Keyword hit',
                                      subtitle: null,
                                      href: '/tasks?panel=11111111-1111-1111-1111-111111111111',
                                      rank: 0,
                                  },
                                  {
                                      module: 'notes',
                                      id: '22222222-2222-2222-2222-222222222222',
                                      title: 'Semantic meaning hit',
                                      excerpt: 'Private excerpt',
                                      related: true,
                                      subtitle: null,
                                      href: '/notes?panel=22222222-2222-2222-2222-222222222222',
                                      rank: 1,
                                  },
                              ]
                            : [
                                  {
                                      module: 'tasks',
                                      id: '11111111-1111-1111-1111-111111111111',
                                      title: 'Keyword hit',
                                      subtitle: null,
                                      href: '/tasks?panel=11111111-1111-1111-1111-111111111111',
                                      rank: 0,
                                  },
                              ],
                        unavailable: [],
                    }),
            }),
        );
        vi.stubGlobal('fetch', fetchMock);

        try {
            renderWithMessages(
                <SearchPaletteProvider enabled={true} semanticEnabled={true} userKey="search-test">
                    <Launcher />
                </SearchPaletteProvider>,
            );

            fireEvent.click(screen.getByRole('button', { name: 'Open search' }));
            const input = screen.getByRole('searchbox');
            fireEvent.change(input, { target: { value: 'budget' } });

            await act(async () => {
                await vi.advanceTimersByTimeAsync(210);
            });
            expect(fetchMock).toHaveBeenCalledTimes(1);
            expect(fetchMock.mock.calls[0]?.[0]).toBe('/search?q=budget&mode=keyword');
            expect(screen.getByRole('button', { name: 'Open Keyword hit' })).toBeTruthy();

            await act(async () => {
                await vi.advanceTimersByTimeAsync(310);
            });
            expect(fetchMock).toHaveBeenCalledTimes(2);
            expect(fetchMock.mock.calls[1]?.[0]).toBe('/search?q=budget&mode=hybrid');
            expect(screen.getByText('Private excerpt')).toBeTruthy();
            fireEvent.click(screen.getByText('Semantic meaning hit'));
            const history = localStorage.getItem('enan.search.recent.search-test');
            expect(history).not.toContain('Semantic meaning hit');
            expect(JSON.parse(history!)).toEqual([{ kind: 'notes', id: '22222222-2222-2222-2222-222222222222' }]);
            expect(history).not.toContain('Private excerpt');
            localStorage.removeItem('enan.search.recent.search-test');
        } finally {
            vi.unstubAllGlobals();
            vi.useRealTimers();
        }
    });

    it('SEARCH-B24 U01 U02 U03 U06 keeps selection and ignores stale and malformed responses', async () => {
        vi.useFakeTimers();
        const replies: ((value: unknown) => void)[] = [];
        const fetchMock = vi.fn(() => new Promise((resolve) => replies.push(resolve)));
        vi.stubGlobal('fetch', fetchMock);
        const respond = (index: number, hits: unknown) =>
            act(async () => {
                replies[index]?.({ ok: true, json: async () => ({ hits, unavailable: [] }) });
            });
        const hit = { id: 'one', module: 'tasks', title: 'Review', subtitle: null, href: '/tasks?panel=one', rank: 1 };
        try {
            renderWithMessages(
                <SearchPaletteProvider enabled semanticEnabled>
                    <Launcher />
                </SearchPaletteProvider>,
            );
            fireEvent.click(screen.getByText('Open search'));
            const input = screen.getByRole('searchbox');
            fireEvent.change(input, { target: { value: 'bu' } });
            await act(async () => vi.advanceTimersByTimeAsync(100));
            fireEvent.change(input, { target: { value: 'budget' } });
            await act(async () => vi.advanceTimersByTimeAsync(199));
            expect(fetchMock).not.toHaveBeenCalled();
            await act(async () => vi.advanceTimersByTimeAsync(1));
            await respond(0, [hit]);
            await act(async () => vi.advanceTimersByTimeAsync(300));
            await respond(1, [{ ...hit, id: 'two', title: 'New first' }, hit]);
            expect(screen.getByRole('button', { name: 'Open Review' })?.getAttribute('aria-current')).toBe('true');
            fireEvent.change(input, { target: { value: 'center' } });
            await act(async () => vi.advanceTimersByTimeAsync(500));
            await respond(3, [hit]);
            await respond(2, [{ ...hit, title: 'Late' }]);
            expect(screen.queryByText('Late')).toBeNull();
            fireEvent.change(input, { target: { value: 'contract' } });
            await act(async () => vi.advanceTimersByTimeAsync(500));
            await respond(4, [hit]);
            await respond(5, [{ id: 'invalid' }]);
            fireEvent.keyDown(input, { key: 'Enter' });
            expect(visit).toHaveBeenCalledTimes(1);
            expect(visit).toHaveBeenCalledWith(hit.href);
        } finally {
            vi.unstubAllGlobals();
            vi.useRealTimers();
        }
    });
});

it('SEARCH-B10 removes legacy metadata and shows only live recent records', async () => {
    const key = 'enan.search.recent.history';
    const record = { kind: 'notes', id: '22222222-2222-2222-2222-222222222222' };
    localStorage.setItem(
        key,
        JSON.stringify([
            { module: 'tasks', id: 'old', title: 'Legacy title' },
            { ...record, title: 'Revoked' },
        ]),
    );
    const fetchMock = vi.fn(async () => ({ ok: true, json: async () => ({ hits: [], unavailable: [] }) }));
    vi.stubGlobal('fetch', fetchMock);
    try {
        renderWithMessages(
            <SearchPaletteProvider enabled userKey="history">
                <Launcher />
            </SearchPaletteProvider>,
        );
        expect(localStorage.getItem(key)).toBe(JSON.stringify([record]));
        fireEvent.click(screen.getByText('Open search'));
        await waitFor(() => expect(localStorage.getItem(key)).toBeNull());
        expect(fetchMock).toHaveBeenCalledTimes(1);
        expect(screen.queryByText('Revoked')).toBeNull();
        expect(screen.queryByText('Legacy title')).toBeNull();
    } finally {
        localStorage.removeItem(key);
        vi.unstubAllGlobals();
    }
});

it('SEARCH-B31 reopens the last phrase, filter and selection with fresh results until dismissed', async () => {
    const hit = { module: 'notes', id: 'one', title: 'First', subtitle: null, rank: 0, href: '/notes?panel=one' };
    const hits = [
        hit,
        { ...hit, id: 'two', title: 'Second', href: '/notes?panel=two' },
        { ...hit, id: 'three', module: 'tasks', title: 'Third' },
    ];
    const fetchMock = vi.fn(async () => ({ ok: true, json: async () => ({ hits, unavailable: [] }) }));
    vi.stubGlobal('fetch', fetchMock);
    try {
        renderWithMessages(
            <SearchPaletteProvider enabled>
                <Launcher />
            </SearchPaletteProvider>,
        );
        const launch = () => fireEvent.click(screen.getByRole('button', { name: 'Open search' }));
        launch();
        fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'budget' } });
        fireEvent.click(await screen.findByRole('button', { name: /Notes/u }));
        fireEvent.click(screen.getByRole('button', { name: 'Open Second' }));
        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
        expect(visit).toHaveBeenCalledWith('/notes?panel=two');
        launch();
        expect(screen.getByRole('searchbox').getAttribute('value')).toBe('budget');
        expect(await screen.findByRole('button', { name: 'Open Second', current: true })).toBeTruthy();
        expect(screen.getByRole('button', { name: /Notes/u, pressed: true })).toBeTruthy();
        expect(fetchMock).toHaveBeenCalledTimes(2);
        fireEvent.click(screen.getByRole('button', { name: 'Close' }));
        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
        launch();
        expect(screen.getByRole('searchbox').getAttribute('value')).toBe('');
    } finally {
        vi.unstubAllGlobals();
    }
});
