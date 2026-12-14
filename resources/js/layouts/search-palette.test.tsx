import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { SearchPaletteProvider, useSearchScope } from './search-palette';

vi.mock('@inertiajs/react', () => ({
    router: { visit: vi.fn() },
}));

vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => true }));

afterEach(cleanup);

function ScopedPage({ label }: { label: string }) {
    useSearchScope(label, () => {});
    return <p>{label}</p>;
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
});
