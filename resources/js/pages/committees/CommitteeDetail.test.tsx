import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

import { CommitteeDetail } from './CommitteeDetail';
import type { CommitteeRecord } from './types';

const act_ = vi.hoisted(() => vi.fn<(method: string, url: string, data?: Record<string, unknown>) => Promise<void>>());

vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: () => act_,
}));
vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => act_.mockReset().mockResolvedValue());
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
    revision: () => 1,
};

const mount = (record: CommitteeRecord = committee) =>
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <CommitteeDetail committee={record} today="2026-12-05" api={api} />
        </ToastHost>,
    );

describe('CommitteeDetail', () => {
    it('COMM-B03: lists the committee’s tasks in the shared sheet and adds a task inline', async () => {
        mount();

        expect(screen.getByRole('link', { name: 'Review the charter' }).getAttribute('href')).toBe(
            `/tasks?view=all&panel=${committee.tasks[0]?.id}`,
        );

        const input = screen.getByRole('textbox', { name: 'Task title' });

        fireEvent.change(input, { target: { value: ' Prepare minutes ' } });
        await act(async () => {
            fireEvent.submit(input);
        });

        expect(act_.mock.calls).toEqual([['post', `/committees/${committee.id}/tasks`, { title: 'Prepare minutes' }]]);
    });

    it('COMM-B03: an archived committee offers no new work', () => {
        mount({ ...committee, status: 'archived' });

        expect(screen.queryByRole('textbox', { name: 'Task title' })).toBeNull();
        expect(screen.queryByRole('link', { name: 'New note' })).toBeNull();
    });

    it('COMM-A05: the activity disclosure names the kind of record and what was done to it', () => {
        mount();

        expect(screen.getByText('Task · Created')).toBeTruthy();
        expect(screen.getByText('Committee · Archived')).toBeTruthy();
        expect(screen.getByText('Note · Updated')).toBeTruthy();
    });

    it('COMM-B03: the notes section says when there are none, and starts a note in the committee', () => {
        mount();

        expect(screen.getByText('No matching results')).toBeTruthy();
        expect(screen.getByRole('link', { name: 'New note' }).getAttribute('href')).toBe(
            `/notes?committee=${committee.id}&new=1`,
        );
    });
});
