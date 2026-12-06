import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityViewSummary, EntityViews } from './EntityViews';
import type { View } from './types';

const views: View[] = [
    { id: 'all', label: 'All tasks' },
    { id: 'today', label: 'Today' },
    { id: 'inbox', label: 'Inbox' },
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

    it('EP-B35: without a rail, the current view and its count open the list of views', () => {
        const open = vi.fn<() => void>();

        renderWithMessages(<EntityViewSummary views={views} counts={counts} current="today" open={open} />);

        fireEvent.click(screen.getByRole('button', { name: /^Today\s*3$/ }));

        expect(open).toHaveBeenCalledOnce();
    });

    it('renders each section heading once before the first view in that group', () => {
        const grouped: View[] = [
            { id: 'inbox', label: 'Inbox', section: 'Capture' },
            { id: 'today', label: 'Today', section: 'Focus' },
            { id: 'overdue', label: 'Overdue', section: 'Focus', tone: 'danger' },
        ];

        renderWithMessages(<EntityViews views={grouped} counts={{ overdue: 2 }} current="today" choose={() => {}} />);

        expect(screen.getAllByText('Capture')).toHaveLength(1);
        expect(screen.getAllByText('Focus')).toHaveLength(1);
    });
});
