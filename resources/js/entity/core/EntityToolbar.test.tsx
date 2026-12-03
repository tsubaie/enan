import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntitySearch, SEARCH_DELAY } from './EntitySearch';
import { narrowed } from './EntityToolbar';

afterEach(() => {
    cleanup();
    vi.useRealTimers();
});

describe('the list bar', () => {
    it('EP-B33: a sort is not a filter', () => {
        expect(narrowed({ view: 'all', q: '', sort: 'title' })).toBe(false);
        expect(narrowed({ view: 'all', q: 'lease', sort: '' })).toBe(true);
        expect(narrowed({ view: 'today', q: '', sort: '' })).toBe(true);
    });

    it("EP-B41: the search field carries the module's name and searches after a pause", () => {
        vi.useFakeTimers();
        const search = vi.fn<(query: string) => void>();

        renderWithMessages(<EntitySearch query="" label="Search tasks" search={search} />);

        const field = screen.getByRole('searchbox', { name: 'Search tasks' });

        fireEvent.change(field, { target: { value: 'le' } });
        fireEvent.change(field, { target: { value: 'lease' } });
        act(() => void vi.advanceTimersByTime(SEARCH_DELAY - 1));

        expect(search).not.toHaveBeenCalled();

        act(() => void vi.advanceTimersByTime(1));

        expect(search).toHaveBeenCalledExactlyOnceWith('lease');
    });
});
