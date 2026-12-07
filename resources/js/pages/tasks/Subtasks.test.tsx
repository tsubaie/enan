import { act, cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import type { BulkAction } from '@/entity/core/types';
import { SaveError } from '@/entity/core/save-queue';
import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { useGroupAction } from './GroupTasks';
import { Subtasks } from './Subtasks';
import type { Subtask, Task, TaskRecord } from './types';

type Write = (method: string, url: string, data?: Record<string, unknown>) => Promise<void>;

const mocks = vi.hoisted(() => ({ act: vi.fn<Write>() }));

vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: () => mocks.act,
}));

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

const line = (id: string, title: string, extra: Partial<Subtask> = {}): Subtask => ({
    id,
    revision: 2,
    title,
    description: null,
    status: 'inbox',
    owner: null,
    priority: null,
    due_date: null,
    band: 'nodate',
    deleted_op_id: null,
    ...extra,
});

const record: TaskRecord = {
    ...line('p', 'Board meeting'),
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-02T09:30:00Z',
    deleted_at: null,
    activity: [],
    comments: [],
    can_comment: true,
    max_pinned_comments: 1,
    subtasks: [line('a', 'Book the room'), line('b', 'Send the agenda', { status: 'completed' }), line('c', 'Print')],
    deleted_subtasks: [line('d', 'Order lunch', { revision: 3, deleted_op_id: 'op-d' })],
};

const amal = { id: 'amal', name: 'Amal', full_name: 'Amal Hassan', color_hue: null, initials: null };

const mount = (task: TaskRecord = record) =>
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <Subtasks task={task} today="2026-12-05" people={[amal]} />
        </ToastHost>,
    );

const click = async (name: string) => {
    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name }));
    });
};

// A line's actions sit behind its menu.
const choose = async (line: string, item: string) => {
    await click(`Actions for ${line}`);
    await act(async () => {
        fireEvent.click(screen.getByRole('menuitem', { name: item }));
    });
};

beforeEach(() => {
    mocks.act.mockReset().mockResolvedValue();
    posted.mockReset();
    server.errors = {};
    server.flash = {};
});
afterEach(cleanup);

describe('Subtasks', () => {
    it('TASKS-B08: lists the checklist in order with its progress and a toggle on each line', () => {
        mount();

        expect(screen.getByRole('heading', { level: 3 }).textContent).toBe('Subtasks1/3');
        // The open lines lead; the completed one follows them.
        expect(screen.getAllByRole('checkbox').map((box) => box.getAttribute('aria-label'))).toEqual([
            'Complete Book the room',
            'Complete Print',
            'Reopen Send the agenda',
        ]);
        expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull();
    });

    it('TASKS-B08: of several completed lines the first shows, and one "Show more" button opens the rest', () => {
        const done = (id: string) => line(id, `Done ${id}`, { status: 'completed' });

        mount({ ...record, subtasks: [line('a', 'Book the room'), done('x'), done('y'), done('z')] });

        const reopen = () => screen.getAllByRole('checkbox', { name: /^Reopen/ });
        const more = screen.getByRole('button', { name: 'Show more' });

        // The next line is part of the button, as a picture of itself: it is not a second control.
        expect(reopen()).toHaveLength(1);
        expect(more.textContent).toBe('Done yShow more');

        fireEvent.click(more);

        expect(reopen()).toHaveLength(3);
        expect(more.textContent).toBe('Show less');
        expect(mocks.act).not.toHaveBeenCalled();
    });

    it('TASKS-B08: Enter adds a line under the record and keeps the field', async () => {
        mount();

        const field = screen.getByRole<HTMLInputElement>('textbox', { name: 'Subtask title' });

        fireEvent.change(field, { target: { value: '  Invite the board  ' } });
        await act(async () => {
            fireEvent.keyDown(field, { key: 'Enter' });
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('post', '/tasks', {
            title: 'Invite the board',
            parent_id: 'p',
        });
        expect(field.value).toBe('');
    });

    it('TASKS-I05: moving a line sends the whole order, and a completed line keeps its place', async () => {
        mount();

        await click('Actions for Book the room');
        expect(screen.getByRole('menuitem', { name: 'Move up' }).getAttribute('aria-disabled')).toBe('true');

        await act(async () => {
            fireEvent.click(screen.getByRole('menuitem', { name: 'Move down' }));
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('put', '/tasks/p/subtask-order', { ids: ['c', 'b', 'a'] });
    });

    it('TASKS-B08: a dragged line rides the pointer, the lines it passes make way, and the order is sent once on release', async () => {
        const { container } = mount();
        // Only open lines carry a grip; the completed one under them is not dragged.
        const rows = [...container.querySelectorAll<HTMLElement>('li.group\\/subtask')].filter((row) =>
            row.querySelector('[title="Drag to reorder"]'),
        );
        const grip = rows[0]!.querySelector<HTMLElement>('[title="Drag to reorder"]')!;

        rows.forEach((row, index) => {
            row.getBoundingClientRect = () => ({ top: index * 40, bottom: index * 40 + 40, height: 40 }) as DOMRect;
        });

        await act(async () => {
            fireEvent.pointerDown(grip);
        });
        await act(async () => {
            fireEvent.pointerMove(grip, { clientY: 60 });
        });
        // Nothing changes place in the page while the pointer is down.
        expect(rows.map((row) => row.style.transform)).toEqual(['translateY(40px)', 'translateY(-40px)']);
        expect(mocks.act).not.toHaveBeenCalled();

        await act(async () => {
            fireEvent.pointerUp(grip);
            await new Promise((resolve) => setTimeout(resolve, 250));
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('put', '/tasks/p/subtask-order', { ids: ['c', 'b', 'a'] });
    });

    it('TASKS-B08: a renamed line saves its own title at its own revision', async () => {
        mount();

        const title = screen.getByRole('textbox', { name: 'Subtask title: Book the room' });

        fireEvent.change(title, { target: { value: 'Book the big room' } });
        await act(async () => {
            fireEvent.blur(title);
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('patch', '/tasks/a', {
            revision: 2,
            title: 'Book the big room',
        });
    });

    it('TASKS-B08: Make a task and the trash write that subtask, and the trash offers Undo', async () => {
        mount();

        await choose('Print', 'Make a task');
        expect(mocks.act).toHaveBeenLastCalledWith('post', '/tasks/c/promotion', { revision: 2 });

        await choose('Print', 'Move to trash');

        const [method, url, data] = mocks.act.mock.calls[1] ?? [];

        expect([method, url]).toEqual(['delete', '/tasks/c']);
        expect(data).toMatchObject({ revision: 2 });
        expect(screen.getAllByText('Subtask moved to trash').length).toBeGreaterThan(0);

        await click('Undo');
        expect(mocks.act).toHaveBeenLastCalledWith('delete', `/tasks/deletions/${String(data?.op)}`);
    });

    it("TASKS-B10: the eye opens an open line's owner and due date, a change saves that subtask, and the trash closes it", async () => {
        mount({
            ...record,
            subtasks: [
                line('a', 'Book the room', {
                    owner: { ...amal, deleted: false },
                    due_date: '2026-12-01',
                    band: 'overdue',
                }),
            ],
        });

        expect(screen.getByText('Amal')).toBeTruthy();

        await click('Subtask details: Book the room');

        const dialog = screen.getByRole('dialog', { name: 'Book the room' });

        await act(async () => {
            fireEvent.click(within(dialog).getByRole('combobox', { name: 'Assignee' }));
        });
        await act(async () => {
            const option = screen.getByRole('option', { name: 'Unassigned' });

            // The list picks what the pointer is on: it has to arrive before it presses.
            fireEvent.pointerMove(option, { pointerType: 'mouse' });
            fireEvent.mouseMove(option);
            fireEvent.pointerDown(option, { pointerType: 'mouse' });
            fireEvent.mouseUp(option);
            fireEvent.click(option);
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('patch', '/tasks/a', { revision: 2, owner_id: null });

        await act(async () => {
            fireEvent.click(within(dialog).getByRole('button', { name: 'Move to trash' }));
        });

        expect(mocks.act).toHaveBeenLastCalledWith('delete', '/tasks/a', expect.objectContaining({ revision: 2 }));
        // The dialog is done with the line it sent away, so an Undo cannot bring the dialog back.
        expect(screen.queryByRole('dialog', { name: 'Book the room' })).toBeNull();
    });

    it('TASKS-I04: a subtask trashed on its own is restored by its operation', async () => {
        mount();
        await click('Restore: Order lunch');

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('post', '/tasks/d/restoration', { revision: 3, op: 'op-d' });
    });

    it('TASKS-B12: a line that changed elsewhere says so', async () => {
        mocks.act.mockRejectedValueOnce(new SaveError('conflict', { revision: 'conflict' }));

        mount();
        await choose('Print', 'Make a task');

        expect(screen.getAllByText('The record changed. Reload before trying again.').length).toBeGreaterThan(0);
    });

    it('a task in the trash shows the subtasks that went with it, and nothing to change', () => {
        mount({ ...record, deleted_at: '2026-12-02T10:00:00Z', deleted_op_id: 'op', deleted_subtasks: [] });

        expect(screen.getAllByRole('listitem')).toHaveLength(3);
        expect(screen.queryByRole('checkbox')).toBeNull();
        expect(screen.queryByRole('textbox')).toBeNull();
        expect(screen.queryByRole('button')).toBeNull();
    });

    it('ACCESS-I07: subtasks with can_edit=false and can_delete=false keep toggle but hide rename and details', () => {
        mount({
            ...record,
            subtasks: [
                { ...line('a', 'Admin subtask'), can_edit: false, can_delete: false },
                { ...line('b', 'My subtask'), can_edit: true, can_delete: true },
            ],
            deleted_subtasks: [],
        });

        expect(screen.getByRole('checkbox', { name: 'Complete Admin subtask' })).toBeTruthy();
        expect(screen.queryByDisplayValue('Admin subtask')).toBeNull();
        expect(screen.queryByRole('button', { name: 'Subtask details: Admin subtask' })).toBeNull();
        expect(screen.getByDisplayValue('My subtask')).toBeTruthy();
        expect(screen.getByRole('button', { name: 'Subtask details: My subtask' })).toBeTruthy();
    });
});

describe('useGroupAction', () => {
    const task = (id: string, extra: Partial<Task> = {}): Task => ({ ...line(id, `Task ${id}`), ...extra });

    function Harness({ tasks, finish }: { tasks: Task[]; finish: (clear: boolean) => void }) {
        const action: BulkAction<Task> = useGroupAction();

        return (
            <>
                <output>{String(action.enabled?.(tasks))}</output>
                {action.render?.(tasks, finish)}
            </>
        );
    }

    it('TASKS-B09: needs two tasks, none with a checklist of its own', () => {
        const { unmount } = renderWithMessages(<Harness tasks={[task('a')]} finish={() => {}} />);

        expect(document.querySelector('output')?.textContent).toBe('false');
        unmount();

        renderWithMessages(
            <Harness tasks={[task('a'), task('b', { subtasks: { done: 0, total: 1 } })]} finish={() => {}} />,
        );

        expect(document.querySelector('output')?.textContent).toBe('false');
    });

    it('TASKS-B09: posts the title and the tasks in the order shown, then clears the selection', async () => {
        const finish = vi.fn<(clear: boolean) => void>();

        renderWithMessages(<Harness tasks={[task('b'), task('a')]} finish={finish} />);

        expect(document.querySelector('output')?.textContent).toBe('true');

        await click('Create');
        expect(posted).not.toHaveBeenCalled();
        expect(screen.getByRole('alert').textContent).toBe('Enter a title before leaving this field.');

        fireEvent.change(screen.getByRole('textbox', { name: 'Task title' }), { target: { value: ' Board meeting ' } });
        await click('Create');

        expect(posted).toHaveBeenCalledExactlyOnceWith('/tasks/groups', {
            title: 'Board meeting',
            ids: ['b', 'a'],
        });
        expect(finish).toHaveBeenCalledExactlyOnceWith(true);
    });

    it('TASKS-B09: a refusal names the tasks that stopped it and keeps the selection', async () => {
        const finish = vi.fn<(clear: boolean) => void>();

        server.errors = { ids: 'rule_violation' };
        server.flash = { refused: ['Has a checklist'] };
        renderWithMessages(<Harness tasks={[task('a'), task('b')]} finish={finish} />);

        fireEvent.change(screen.getByRole('textbox', { name: 'Task title' }), { target: { value: 'Board meeting' } });
        await click('Create');

        expect(screen.getByRole('alert').textContent).toContain('Has a checklist');
        expect(finish).not.toHaveBeenCalled();
    });
});
