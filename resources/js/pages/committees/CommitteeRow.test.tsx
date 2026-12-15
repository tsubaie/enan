import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { CommitteeRow } from './CommitteeRow';
import type { Committee } from './types';

afterEach(cleanup);

const committee: Committee = {
    id: '0195c1f0-0000-7000-8000-00000000000c',
    revision: 1,
    name: 'Audit Committee',
    ownership: 'Board of directors',
    scope: 'internal',
    status: 'active',
    stats: { open: 3, completed: 1, overdue: 2, today: 1 },
    last_note_date: '2026-11-30',
    deleted_at: null,
};

describe('CommitteeRow', () => {
    it('COMM-B02: a card says whose the committee is, what is open, late and due today, and when it last met', () => {
        renderWithMessages(<CommitteeRow committee={committee} today="2026-12-14" />);

        expect(screen.getByText('Audit Committee')).toBeTruthy();
        expect(screen.getByText('Board of directors').closest('[data-card-facts]')).toBeTruthy();
        expect(screen.queryByText('3 open tasks')).toBeNull();
        expect(screen.getByText('2 late').className).toContain('text-danger');
        expect(screen.getByText('1 due today').className).toContain('text-accent');
        const pill = screen.getByRole('progressbar', { name: '1 of 4 tasks completed' }).parentElement;
        expect(pill?.parentElement?.lastElementChild).toBe(pill);
        expect(screen.getByText('Last note: Nov 30, 2026')).toBeTruthy();
        // The view and the group heading already say these.
        expect(screen.queryByText('Internal')).toBeNull();
        expect(screen.queryByText('Archived')).toBeNull();
    });

    it('COMM-B02: a committee with no work says so, and an archived one is marked', () => {
        renderWithMessages(
            <CommitteeRow
                today="2026-12-14"
                committee={{
                    ...committee,
                    status: 'archived',
                    ownership: null,
                    last_note_date: null,
                    stats: { open: 0, completed: 0, overdue: 0, today: 0 },
                }}
            />,
        );

        expect(screen.getByText('No open tasks')).toBeTruthy();
        expect(screen.queryByText(/late/u)).toBeNull();
        expect(screen.queryByRole('progressbar')).toBeNull();
        expect(screen.queryByText(/Last note/u)).toBeNull();
        expect(screen.getByText('Archived')).toBeTruthy();
    });

    it('COMM-B08: displays the Chair name and additional member count when a roster is defined', () => {
        renderWithMessages(
            <CommitteeRow
                today="2026-12-14"
                committee={{
                    ...committee,
                    chair: 'Noura Al-Mansoor',
                    member_count: 6,
                }}
            />,
        );

        expect(screen.getByText('Noura Al-Mansoor')).toBeTruthy();
        expect(screen.getByText('+5')).toBeTruthy();
        expect(screen.queryByText('Board of directors')).toBeNull();
    });

    it('COMM-B02: a recent last note reads as days ago, an older one as its date', () => {
        renderWithMessages(
            <CommitteeRow committee={{ ...committee, last_note_date: '2026-12-12' }} today="2026-12-14" />,
        );
        expect(screen.getByText('Last note: 2 days ago')).toBeTruthy();
    });
});
