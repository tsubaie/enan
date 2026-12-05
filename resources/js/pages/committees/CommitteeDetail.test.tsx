import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { CommitteeDetail } from './CommitteeDetail';
import type { CommitteeRecord } from './types';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

afterEach(cleanup);

const committee: CommitteeRecord = {
    id: '0195c1f0-0000-7000-8000-00000000000c',
    revision: 1,
    name: 'Audit Committee',
    ownership: null,
    scope: 'internal',
    status: 'active',
    stats: { open: 1, completed: 0, overdue: 0, today: 0 },
    last_note_date: null,
    deleted_at: null,
    description: null,
    tasks: [
        {
            id: '0195c1f0-0000-7000-8000-0000000000a1',
            revision: 1,
            title: 'Review the charter',
            description: null,
            status: 'next_action',
            priority: null,
            due_date: null,
            band: 'nodate',
            owner: null,
        },
    ],
    notes: [],
    note_count: 0,
    linked_activity: [
        { id: 'a2', kind: 'task', action: 'task.created', at: '2026-12-01T09:00:00Z' },
        { id: 'a1', kind: 'committee', action: 'committee.archived', at: '2026-11-30T09:00:00Z' },
        { id: 'a0', kind: 'note', action: 'note.title_changed', at: '2026-11-29T09:00:00Z' },
    ],
    created_at: '2026-11-01T09:00:00Z',
    updated_at: '2026-12-01T09:00:00Z',
    deleted_op_id: null,
    activity: [],
};

const api = {
    save: vi.fn<(patch: object) => void>(),
    errors: {},
    close: () => {},
    settled: (run: () => void) => run(),
};

const mount = (record: CommitteeRecord = committee) =>
    renderWithMessages(<CommitteeDetail committee={record} today="2026-12-05" api={api} />);

describe('CommitteeDetail', () => {
    it('COMM-B03: the tasks tab lists the committee’s tasks under their band, and starts a task in it', () => {
        mount();

        expect(screen.getByText('No date')).toBeTruthy();
        expect(screen.getByRole('link', { name: /Review the charter/u }).getAttribute('href')).toBe(
            `/tasks?view=all&panel=${committee.tasks[0]?.id}`,
        );
        expect(screen.getByRole('link', { name: 'New task' }).getAttribute('href')).toBe(
            `/tasks?view=all&committee=${committee.id}&new=1`,
        );
    });

    it('COMM-B03: an archived committee offers no new work', () => {
        mount({ ...committee, status: 'archived' });

        expect(screen.queryByRole('link', { name: 'New task' })).toBeNull();
    });

    it('COMM-A05: the activity tab names the kind of record and what was done to it', () => {
        mount();
        fireEvent.click(screen.getByRole('radio', { name: 'Activity' }));

        expect(screen.getByText('Task · Created')).toBeTruthy();
        expect(screen.getByText('Committee · Archived')).toBeTruthy();
        expect(screen.getByText('Note · Updated')).toBeTruthy();
    });

    it('COMM-B03: the notes tab says when there are none, and starts a note in the committee', () => {
        mount();
        fireEvent.click(screen.getByRole('radio', { name: 'Notes' }));

        expect(screen.getByText('No matching results')).toBeTruthy();
        expect(screen.getByRole('link', { name: 'New note' }).getAttribute('href')).toBe(
            `/notes?committee=${committee.id}&new=1`,
        );
    });
});
