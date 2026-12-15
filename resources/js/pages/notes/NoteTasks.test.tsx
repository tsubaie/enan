import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { posted } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { NoteTasks } from './NoteTasks';
import type { NoteRecord } from './types';

const act_ = vi.hoisted(() => vi.fn<(method: string, url: string, data?: Record<string, unknown>) => Promise<void>>());

vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: () => act_,
}));
vi.mock('@inertiajs/react', async () => ({
    Form: (await import('@/testing/inertia')).Form,
    Link: ({ href, children }: { href: string; children: React.ReactNode }) => <a href={href}>{children}</a>,
    router: { reload: vi.fn<() => void>() },
    usePage: () => ({ url: '/notes?panel=n', props: {} }),
}));

const note = {
    id: 'n',
    title: 'Board meeting',
    deleted_at: null,
    tasks: [
        { id: 'a', revision: 1, title: 'Call the bank', status: 'inbox' },
        { id: 'b', revision: 3, title: 'Send the pack', status: 'completed' },
    ],
} as unknown as NoteRecord;

const mount = (changes: Partial<NoteRecord> = {}) =>
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <NoteTasks note={{ ...note, ...changes }} attachable={[{ id: 'c', title: 'Free task' }]} />
        </ToastHost>,
    );

beforeEach(() => act_.mockReset().mockResolvedValue());
afterEach(cleanup);

describe('NoteTasks', () => {
    it('NOTES-B09 EP-B57: the note lists its tasks, each a way to its record and back, with how many are done', () => {
        mount();

        expect(screen.getByRole('link', { name: 'Call the bank' }).getAttribute('href')).toBe(
            '/tasks?view=all&panel=a&return_to=%2Fnotes%3Fpanel%3Dn',
        );
        expect(screen.getByText('1 open, 1 done')).toBeTruthy();
        expect(screen.getByRole('checkbox', { name: 'Reopen Send the pack' })).toBeTruthy();
    });

    it('NOTES-B09: a title and Enter add a task to the note, and a task is let go by its button', async () => {
        mount();

        const input = screen.getByRole('textbox', { name: 'Task title' });

        fireEvent.change(input, { target: { value: ' Book the room ' } });
        await act(async () => {
            fireEvent.submit(input);
        });
        await act(async () => {
            fireEvent.click(screen.getByRole('button', { name: 'Detach Call the bank' }));
        });

        expect(posted).toHaveBeenCalledWith('/notes/n/tasks', { title: 'Book the room' });
        expect(act_.mock.calls).toEqual([['delete', '/notes/n/tasks/a']]);
    });

    it('NOTES-I06: a note in the trash shows its tasks and takes no more', () => {
        mount({ deleted_at: '2026-12-01T00:00:00Z' });

        expect(screen.getByText('Call the bank')).toBeTruthy();
        expect(screen.queryByRole('textbox')).toBeNull();
        expect(screen.queryByRole('button', { name: /Detach/u })).toBeNull();
    });
});
