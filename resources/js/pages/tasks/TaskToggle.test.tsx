import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { SaveError } from '@/entity/core/save-queue';
import { renderWithMessages } from '@/testing/render';

import { TaskToggle } from './TaskToggle';

const act_ = vi.hoisted(() => vi.fn<(method: string, url: string, data?: Record<string, unknown>) => Promise<void>>());
const actionFor = vi.hoisted(() => vi.fn<(list: string) => void>());

vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: (list: string) => {
        actionFor(list);

        return act_;
    },
}));

const task = { id: 'a', title: 'Send the board pack', revision: 4, status: 'inbox' as const };

function mount(props: Partial<Parameters<typeof TaskToggle>[0]> = {}) {
    return renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <TaskToggle task={task} {...props} />
        </ToastHost>,
    );
}

const click = async (name: string | RegExp, role = 'button') => {
    await act(async () => {
        fireEvent.click(screen.getByRole(role, { name }));
    });
};

beforeEach(() => {
    act_.mockReset().mockResolvedValue();
    actionFor.mockReset();
});
afterEach(cleanup);

describe('TaskToggle', () => {
    it('HOME-B08: on Home, a completion asks for the home summary again rather than the task list', async () => {
        mount({ list: 'home' });
        await click('Complete Send the board pack', 'checkbox');

        expect(actionFor).toHaveBeenLastCalledWith('home');
        expect(act_.mock.calls[0]?.slice(0, 2)).toEqual(['post', '/tasks/a/completion']);
    });

    it('TASKS-B02a: the completion check and Undo expire after eight seconds', async () => {
        vi.useFakeTimers();
        try {
            mount();
            await click('Complete Send the board pack', 'checkbox');
            expect(document.querySelector('[data-slot="toast-content"] > .lucide-circle-check')).toBeTruthy();
            await act(async () => {
                await vi.advanceTimersByTimeAsync(7900);
            });
            expect(screen.getByText('Task completed')).toBeTruthy();
            await act(async () => {
                await vi.advanceTimersByTimeAsync(600);
            });
            expect(screen.queryByText('Task completed')).toBeNull();
        } finally {
            vi.useRealTimers();
        }
    });

    it('TASKS-B02a: the completion receipt waits while the toast stack is hovered', async () => {
        vi.useFakeTimers();
        try {
            mount();
            await click('Complete Send the board pack', 'checkbox');
            const stack = document.querySelector<HTMLElement>('[data-slot="toast-viewport"]')!;
            await act(async () => {
                fireEvent.mouseEnter(stack);
                await vi.advanceTimersByTimeAsync(10_000);
            });
            expect(screen.getByText('Task completed')).toBeTruthy();
            await act(async () => {
                fireEvent.mouseLeave(stack);
                await vi.advanceTimersByTimeAsync(9_000);
            });
            expect(screen.queryByText('Task completed')).toBeNull();
        } finally {
            vi.useRealTimers();
        }
    });

    it('a task list refreshes its own rows by default', () => {
        mount();

        expect(actionFor).toHaveBeenLastCalledWith('tasks');
    });

    it('TASKS-B02a: completing posts the revision and an operation id, then offers Undo for that operation', async () => {
        const onCompleted = vi.fn<() => void>();

        mount({ panel: { close: onCompleted, settled: (action) => action(), revision: () => 5 } });
        await click('Mark complete');

        const [method, url, data] = act_.mock.calls[0] ?? [];

        expect([method, url]).toEqual(['post', '/tasks/a/completion']);
        expect(data).toMatchObject({ revision: 5, force: false });
        expect(onCompleted).toHaveBeenCalledOnce();
        expect(screen.getByText('Task completed')).toBeTruthy();

        await click('Undo');
        expect(act_).toHaveBeenLastCalledWith('delete', '/tasks/a/completion', { op: data?.op });
    });

    it('TASKS-A03: open subtasks are named, and confirming completes them too', async () => {
        act_.mockRejectedValueOnce(new SaveError('invalid', { subtasks: 'rule_violation' }, { open_subtasks: 2 }));

        mount();
        await click('Complete Send the board pack', 'checkbox');

        expect(screen.getByRole('dialog', { name: 'Complete this task and its subtasks?' })).toBeTruthy();
        expect(screen.getByText('2 unfinished subtasks remain.')).toBeTruthy();

        await click('Complete all');

        expect(act_.mock.calls[1]?.[2]).toMatchObject({ revision: 4, force: true });
        expect(screen.getByText('Task completed with 2 subtasks')).toBeTruthy();
    });

    it('TASKS-B02b: a completed task is reopened, with no toast', async () => {
        mount({ task: { ...task, status: 'completed' } });
        await click('Reopen Send the board pack', 'checkbox');

        expect(act_).toHaveBeenCalledExactlyOnceWith('post', '/tasks/a/reopening', { revision: 4 });
        expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull();
    });

    it('TASKS-B12: a stale completion says the record changed', async () => {
        act_.mockRejectedValueOnce(new SaveError('conflict', { revision: 'conflict' }));

        mount();
        await click('Complete Send the board pack', 'checkbox');

        expect(screen.getAllByText('The record changed. Reload before trying again.').length).toBeGreaterThan(0);
    });
});
