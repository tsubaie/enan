import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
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
});
