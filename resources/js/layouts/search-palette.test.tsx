import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { SearchPaletteProvider, useGlobalSearch, useSearchScope } from './search-palette';

vi.mock('@inertiajs/react', () => ({
    router: { visit: vi.fn() },
}));

vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => true }));

afterEach(cleanup);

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
            expect(screen.getByText('Keyword hit')).toBeTruthy();

            await act(async () => {
                await vi.advanceTimersByTimeAsync(310);
            });
            expect(fetchMock).toHaveBeenCalledTimes(2);
            expect(fetchMock.mock.calls[1]?.[0]).toBe('/search?q=budget&mode=hybrid');
            fireEvent.click(screen.getByText('Semantic meaning hit'));
            const history = localStorage.getItem('enan.search.recent.search-test');
            expect(history).toContain('Semantic meaning hit');
            expect(history).not.toContain('Private excerpt');
            localStorage.removeItem('enan.search.recent.search-test');
        } finally {
            vi.unstubAllGlobals();
            vi.useRealTimers();
        }
    });
});
