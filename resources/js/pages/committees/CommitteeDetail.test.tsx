import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CommitteeDetail } from './CommitteeDetail';
import type { CommitteeRecord } from './types';

const act_ = vi.hoisted(() => vi.fn<(method: string, url: string, data?: Record<string, unknown>) => Promise<void>>());

vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: () => act_,
}));
vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    act_.mockReset().mockResolvedValue();
    posted.mockClear();
    server.errors = {};
});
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
    it('COMM-B03: a committee whose tasks are all completed links to them', () => {
        mount({ ...committee, tasks: [], stats: { ...committee.stats, open: 0, completed: 1 } });

        expect(screen.queryByRole('link', { name: /open tasks/ })).toBeNull();
        expect(screen.getByRole('link', { name: 'View completed tasks (1)' }).getAttribute('href')).toBe(
            `/tasks?view=completed&committee=${committee.id}&return_to=%2F`,
        );
    });

    it('COMM-B03 EP-B57: lists the committee’s tasks in the shared sheet and adds a task inline', async () => {
        mount();

        expect(screen.getByRole('link', { name: 'Review the charter' }).getAttribute('href')).toBe(
            `/tasks?view=all&panel=${committee.tasks[0]?.id}&return_to=%2F`,
        );

        const input = screen.getByRole('textbox', { name: 'Task title' });

        fireEvent.change(input, { target: { value: ' Prepare minutes ' } });
        await act(async () => {
            fireEvent.submit(input);
        });

        expect(posted).toHaveBeenCalledWith(`/committees/${committee.id}/tasks`, { title: 'Prepare minutes' });
    });

    it('COMM-B03: an archived committee offers no new work', () => {
        mount({ ...committee, status: 'archived' });

        expect(screen.queryByRole('textbox', { name: 'Task title' })).toBeNull();
        expect(screen.queryByRole('link', { name: 'New note' })).toBeNull();
    });

    it('COMM-B03: the notes section says when there are none, and starts a note in the committee', () => {
        mount();

        expect(screen.getByText('No matching results')).toBeTruthy();
        expect(screen.getByRole('link', { name: 'New note' }).getAttribute('href')).toBe(
            `/notes?committee=${committee.id}&new=1`,
        );
    });

    it('COMM-B08: a duplicate member stays editable and posts the named role on retry', async () => {
        mount();
        fireEvent.click(screen.getByRole('button', { name: 'Add member' }));
        const name = await screen.findByPlaceholderText('Enter member name…');
        fireEvent.change(name, { target: { value: 'Sara' } });
        server.errors = { name: 'duplicate' };
        fireEvent.submit(name);
        expect(screen.getByRole('alert').textContent).toContain('already on this committee');
        server.errors = {};
        fireEvent.change(name, { target: { value: 'Amal' } });
        fireEvent.submit(name);
        expect(posted).toHaveBeenLastCalledWith(`/committees/${committee.id}/members`, {
            name: 'Amal',
            role: 'member',
        });
    });

    it('COMM-B09: a decision posts the suggested code, date and status and preserves a refused title', async () => {
        mount({ ...committee, next_decision_code: 'RES-2026-02' });
        fireEvent.click(screen.getByRole('button', { name: 'Log decision' }));
        const title = await screen.findByPlaceholderText('What did the committee decide?');
        fireEvent.change(title, { target: { value: 'Approve minutes' } });
        server.errors = { reference_code: 'duplicate' };
        fireEvent.submit(title);
        expect(screen.getByRole('alert').textContent).toContain('already exists');
        expect(screen.getByDisplayValue('Approve minutes')).toBeTruthy();
        expect(posted).toHaveBeenCalledWith(`/committees/${committee.id}/decisions`, {
            reference_code: 'RES-2026-02',
            decision_date: '2026-12-05',
            title: 'Approve minutes',
            rationale: '',
            status: 'pending_implementation',
        });
    });

    it('COMM-B08 COMM-B09: renders free-text members without people links and logs/manages decisions', async () => {
        mount({
            ...committee,
            next_decision_code: 'RES-2026-02',
            members: [
                {
                    id: 'm1',
                    revision: 1,
                    name: 'Noura Al-Mansoor',
                    role: 'chair',
                    sort_order: 0,
                },
                {
                    id: 'm2',
                    revision: 1,
                    name: 'Sara Al-Qahtani',
                    role: 'secretary',
                    sort_order: 1,
                },
            ],
            decisions: [
                {
                    id: 'd1',
                    revision: 1,
                    reference_code: 'RES-2026-01',
                    title: 'Approve Q4 CapEx reallocation',
                    rationale: 'Subject to legal review',
                    decision_date: '2026-12-01',
                    status: 'pending_implementation',
                    source_note: null,
                    tasks_total: 1,
                    tasks_completed: 1,
                },
            ],
        });

        // Members are plain text, not links to /people.
        expect(screen.queryByRole('link', { name: /Noura Al-Mansoor/u })).toBeNull();
        expect(screen.getAllByText('Noura Al-Mansoor').length).toBeGreaterThan(0);

        fireEvent.click(screen.getByRole('button', { name: 'Follow-up task' }));
        const title = screen.getByRole('textbox', { name: 'Follow-up task' });
        fireEvent.change(title, { target: { value: 'Send minutes' } });
        fireEvent.submit(title);
        expect(posted).toHaveBeenCalledWith(`/committees/${committee.id}/decisions/d1/tasks`, {
            title: 'Send minutes',
        });
        expect(screen.queryByRole('textbox', { name: 'Follow-up task' })).toBeNull();

        // Decision card shows reference code, statement, and mark-implemented button when all tasks are done.
        expect(screen.getByText('RES-2026-01')).toBeTruthy();
        expect(screen.getByText('Approve Q4 CapEx reallocation')).toBeTruthy();

        await act(async () => {
            fireEvent.click(screen.getByRole('button', { name: 'Mark implemented' }));
        });
        expect(act_.mock.calls).toEqual([
            ['patch', `/committees/${committee.id}/decisions/d1`, { revision: 1, status: 'implemented' }],
        ]);

        act_.mockClear();
        await act(async () => {
            fireEvent.click(screen.getByRole('button', { name: 'Remove Sara Al-Qahtani' }));
        });
        expect(act_.mock.calls).toEqual([['delete', `/committees/${committee.id}/members/m2`]]);
    });
});
