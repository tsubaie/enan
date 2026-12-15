import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { NoteRow } from './NoteRow';
import type { Note } from './types';

afterEach(cleanup);

const note: Note = {
    id: '0195c1f0-0000-7000-8000-00000000000a',
    revision: 1,
    title: 'Board prep',
    note_type: 'board_meeting',
    note_date: '2026-12-04',
    band: 'week',
    tags: ['board'],
    archived_at: null,
    open_tasks: 0,
    done_tasks: 0,
};

const row = (changes: Partial<Note>) =>
    renderWithMessages(<NoteRow note={{ ...note, ...changes }} today="2026-12-05" />);

describe('NoteRow', () => {
    it('NOTES-B02: a card shows the title, the type and the date in words', () => {
        row({});

        expect(screen.getByText('Board prep')).toBeTruthy();
        expect(screen.getByText('Board meeting')).toBeTruthy();
        expect(screen.getByText('board')).toBeTruthy();
        expect(screen.getByText('Yesterday')).toBeTruthy();
        expect(screen.queryByText('Archived')).toBeNull();
    });

    it('NOTES-B06: the committee sits below the title without a body excerpt', () => {
        row({
            committee: { id: 'c1', name: 'Finance', status: 'active', deleted: false },
        });
        const summary = screen.getByText('Board prep').closest('[data-card-title]')?.parentElement?.parentElement;
        expect(summary?.textContent).toBe('Board prepFinance');
        expect(summary?.contains(screen.getByText('Finance'))).toBe(true);
    });

    it('NOTES-B02: an archived note found by a search is flagged, and an older date is written out', () => {
        row({ note_type: null, archived_at: '2026-12-01T00:00:00Z', note_date: '2026-11-01' });

        expect(screen.getByText('Archived')).toBeTruthy();
        expect(screen.getByText('Nov 1, 2026')).toBeTruthy();
    });

    it('NOTES-B09: a note with tasks says how many of them are done', () => {
        row({ open_tasks: 2, done_tasks: 1, tags: ['a', 'b', 'c'] });

        expect(screen.getByText('2 open, 1 done')).toBeTruthy();
        const pill = screen.getByRole('progressbar').parentElement;
        expect(pill?.parentElement?.lastElementChild).toBe(pill);
        // The card has room for two tags; the rest are in the record.
        expect(screen.getByText('b')).toBeTruthy();
        expect(screen.queryByText('c')).toBeNull();
    });

    it('up to five days back reads as days ago, older is the date, and the days either side of today are words', () => {
        row({ note_date: '2026-12-01' });
        expect(screen.getByText('4 days ago')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-11-30' });
        expect(screen.getByText('5 days ago')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-11-29' });
        expect(screen.getByText('Nov 29, 2026')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-12-04' });
        expect(screen.getByText('Yesterday')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-12-06' });
        expect(screen.getByText('Tomorrow')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-12-05' });
        expect(screen.getByText('Today')).toBeTruthy();
    });
});
