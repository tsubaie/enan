import { describe, expect, it, vi } from 'vite-plus/test';

import { SaveError, createSaveQueue } from './save-queue';
import type { SaveState } from './types';

type Task = { id: string; revision: number; title?: string; priority?: string };
type Patch = Partial<Pick<Task, 'title' | 'priority'>>;

function deferred<T>() {
    let resolve!: (value: T) => void;
    let reject!: (reason: unknown) => void;
    const promise = new Promise<T>((yes, no) => {
        resolve = yes;
        reject = no;
    });

    return { promise, resolve, reject };
}

function setup() {
    const calls: { revision: number; input: Patch; done: ReturnType<typeof deferred<Task>> }[] = [];
    const states: SaveState[] = [];
    const queue = createSaveQueue<Task, Patch>(
        (_id, revision, input) => {
            const done = deferred<Task>();

            calls.push({ revision, input, done });

            return done.promise;
        },
        (state) => states.push(state),
    );

    return { calls, states, queue };
}

const task: Task = { id: 'a', revision: 1 };
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('save queue', () => {
    it('EP-B10: one request is in flight, and newer edits merge into the next', async () => {
        const { calls, states, queue } = setup();

        queue.save(task, { title: 'One' });
        queue.save(task, { title: 'Two' });
        queue.save(task, { priority: 'high' });

        expect(calls).toHaveLength(1);
        expect(calls[0]?.input).toEqual({ title: 'One' });

        calls[0]?.done.resolve({ id: 'a', revision: 2 });
        await tick();

        // The second request carries the merged edits and the revision the first one returned.
        expect(calls).toHaveLength(2);
        expect(calls[1]).toMatchObject({ revision: 2, input: { title: 'Two', priority: 'high' } });

        calls[1]?.done.resolve({ id: 'a', revision: 3 });

        expect(await queue.settle()).toBe(true);
        expect(states).toEqual(['saving', 'saved', 'saving', 'saved']);
        expect(queue.latest()?.revision).toBe(3);
    });

    it('EP-B10: a failed save keeps its edits and sends them again on Retry', async () => {
        const { calls, states, queue } = setup();

        queue.save(task, { title: 'One' });
        calls[0]?.done.reject(new SaveError('failed'));
        await tick();
        queue.save(task, { priority: 'high' });

        expect(calls).toHaveLength(1);
        expect(await queue.settle()).toBe(false);

        const retry = queue.retry();

        expect(calls[1]).toMatchObject({ revision: 1, input: { title: 'One', priority: 'high' } });

        calls[1]?.done.resolve({ id: 'a', revision: 2 });
        await retry;

        expect(states).toEqual(['saving', 'error', 'saving', 'saved']);
    });

    it('TASKS-B12: after a conflict, Retry reloads the record and reapplies the edits', async () => {
        const { calls, states, queue } = setup();
        const reload = vi.fn<() => Promise<Task>>().mockResolvedValue({ id: 'a', revision: 5 });

        queue.save(task, { title: 'Mine' });
        calls[0]?.done.reject(new SaveError('conflict'));
        await tick();

        expect(states).toEqual(['saving', 'conflict']);

        const retry = queue.retry(reload);

        await tick();

        expect(calls[1]).toMatchObject({ revision: 5, input: { title: 'Mine' } });

        calls[1]?.done.resolve({ id: 'a', revision: 6 });
        await retry;

        expect(await queue.settle()).toBe(true);
    });

    it('EP-B10: after a conflict, a record that came back read-only drops the edits', async () => {
        const { calls, states, queue } = setup();

        queue.save(task, { title: 'Mine' });
        calls[0]?.done.reject(new SaveError('conflict'));
        await tick();
        await queue.retry(
            () => Promise.resolve({ id: 'a', revision: 5 }),
            () => true,
        );

        expect(calls).toHaveLength(1);
        expect(await queue.settle()).toBe(true);
        expect(states.at(-1)).toBe('idle');
    });

    it('EP-B11: Discard drops what failed and settles', async () => {
        const { calls, states, queue } = setup();

        queue.save(task, { title: 'One' });
        calls[0]?.done.reject(new SaveError('failed'));
        await tick();
        queue.discard();

        expect(await queue.settle()).toBe(true);
        expect(states.at(-1)).toBe('idle');
    });

    it('EP-B10: fixing a validation error saves immediately without clicking Retry', async () => {
        const { calls, states, queue } = setup();

        queue.save(task, { title: '' });
        calls[0]?.done.reject(new SaveError('invalid', { title: 'required' }));
        await tick();

        expect(states).toEqual(['saving', 'error']);

        queue.save(task, { title: 'Fixed' });
        await tick();

        expect(calls).toHaveLength(2);
        expect(calls[1]?.input).toEqual({ title: 'Fixed' });

        calls[1]?.done.resolve({ id: 'a', revision: 2 });
        await tick();

        expect(states).toEqual(['saving', 'error', 'saving', 'saved']);
        expect(await queue.settle()).toBe(true);
    });
});
