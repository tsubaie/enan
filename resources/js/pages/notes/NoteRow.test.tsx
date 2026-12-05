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
};

const row = (changes: Partial<Note>) =>
    renderWithMessages(<NoteRow note={{ ...note, ...changes }} today="2026-12-05" />);

describe('NoteRow', () => {
    it('NOTES-B02: a card shows the title, the type and the date in words', () => {
        row({});

        expect(screen.getByText('Board prep')).toBeTruthy();
        expect(screen.getByText('Board meeting')).toBeTruthy();
        expect(screen.getByText('Yesterday')).toBeTruthy();
        expect(screen.queryByText('Archived')).toBeNull();
    });

    it('NOTES-B02: an archived note found by a search is flagged, and an older date is written out', () => {
        row({ note_type: null, archived_at: '2026-12-01T00:00:00Z', note_date: '2026-11-01' });

        expect(screen.getByText('Archived')).toBeTruthy();
        expect(screen.getByText('Nov 1, 2026')).toBeTruthy();
    });

    it('the rest of the past week is a weekday, and the days either side of today are words', () => {
        row({ note_date: '2026-12-01' });
        expect(screen.getByText('Tuesday')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-12-06' });
        expect(screen.getByText('Tomorrow')).toBeTruthy();
        cleanup();

        row({ note_date: '2026-12-05' });
        expect(screen.getByText('Today')).toBeTruthy();
    });
});
