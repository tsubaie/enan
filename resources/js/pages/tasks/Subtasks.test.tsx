import { act, cleanup, fireEvent, screen } from '@testing-library/react';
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
    subtasks: [line('a', 'Book the room'), line('b', 'Send the agenda', { status: 'completed' }), line('c', 'Print')],
    deleted_subtasks: [line('d', 'Order lunch', { revision: 3, deleted_op_id: 'op-d' })],
};

const mount = (task: TaskRecord = record) =>
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <Subtasks task={task} />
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
        expect(screen.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
            '',
            'Send the agenda',
            '',
            'Order lunchRestore',
        ]);
        expect(screen.getByRole('checkbox', { name: 'Complete Book the room' })).toBeTruthy();
        expect(screen.getByRole('checkbox', { name: 'Reopen Send the agenda' })).toBeTruthy();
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

    it('TASKS-I05: moving a line sends the whole order', async () => {
        mount();

        await click('Actions for Book the room');
        expect(screen.getByRole('menuitem', { name: 'Move up' }).getAttribute('aria-disabled')).toBe('true');

        await act(async () => {
            fireEvent.click(screen.getByRole('menuitem', { name: 'Move down' }));
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('put', '/tasks/p/subtask-order', { ids: ['b', 'a', 'c'] });
    });

    it('TASKS-B08: a dragged line rides the pointer, the lines it passes make way, and the order is sent once on release', async () => {
        const { container } = mount();
        const rows = [...container.querySelectorAll<HTMLElement>('li.group\\/subtask')];
        const grip = rows[0]!.querySelector<HTMLElement>('[title="Drag to reorder"]')!;

        rows.forEach((row, index) => {
            row.getBoundingClientRect = () => ({ top: index * 40, bottom: index * 40 + 40, height: 40 }) as DOMRect;
        });

        await act(async () => {
            fireEvent.pointerDown(grip);
        });
        await act(async () => {
            fireEvent.pointerMove(grip, { clientY: 110 });
        });
        // Nothing changes place in the page while the pointer is down.
        expect(rows.map((row) => row.style.transform)).toEqual([
            'translateY(80px)',
            'translateY(-40px)',
            'translateY(-40px)',
        ]);
        expect(mocks.act).not.toHaveBeenCalled();

        await act(async () => {
            fireEvent.pointerUp(grip);
            await new Promise((resolve) => setTimeout(resolve, 250));
        });

        expect(mocks.act).toHaveBeenCalledExactlyOnceWith('put', '/tasks/p/subtask-order', { ids: ['b', 'c', 'a'] });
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
