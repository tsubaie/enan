import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityStats, EntityViews } from './EntityViews';
import type { View } from './types';

const views: View[] = [
    { id: 'all', label: 'All tasks' },
    { id: 'today', label: 'Today', featured: 1 },
    { id: 'inbox', label: 'Inbox', featured: 0 },
];
const counts = { all: 12, today: 3 };

afterEach(cleanup);

describe('EntityViews', () => {
    it('TASKS-B16: every view shows its count and marks the current one', () => {
        const choose = vi.fn<(view: string) => void>();

        renderWithMessages(<EntityViews views={views} counts={counts} current="today" choose={choose} />);

        expect(screen.getByRole('button', { name: /^All tasks\s*12$/ })).toBeTruthy();
        expect(screen.getByRole('button', { name: /^Inbox\s*0$/ }).getAttribute('aria-pressed')).toBe('false');
        expect(screen.getByRole('button', { name: /^Today\s*3$/ }).getAttribute('aria-pressed')).toBe('true');

        fireEvent.click(screen.getByRole('button', { name: /^All tasks\s*12$/ }));

        expect(choose).toHaveBeenCalledWith('all');
    });

    it('EP-B35: the strip shows only the featured views, in their featured order', () => {
        renderWithMessages(<EntityStats views={views} counts={counts} current="all" choose={() => {}} />);

        expect(screen.getAllByRole('button').map((button) => button.textContent)).toEqual(['Inbox0', 'Today3']);
    });
});
