import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import type { Notice } from '@/components/NotificationList';
import { renderWithMessages } from '@/testing/render';

import Index from './Index';

type Options = { onStart?: () => void; onFinish?: () => void };

const visits = vi.hoisted(() => [] as Options[]);

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
    router: { get: (_url: string, _data: unknown, options: Options) => visits.push(options), post: vi.fn() },
}));
vi.mock('@/layouts/AppShell', () => ({ AppShell: () => null, ShellTitle: () => null }));

const notice: Notice = {
    id: 'n1',
    kind: 'task.assigned',
    title: 'Send the board pack',
    actor: 'Sara',
    read: false,
    created_at: '2026-12-06T10:00:00Z',
};

afterEach(cleanup);

describe('notifications page', () => {
    it('NOTIF-B20: a changed filter shows placeholder lines until the feed arrives', () => {
        renderWithMessages(
            <Index feed={{ items: [notice], unread: 1, total: 1 }} filters={{ unread: false, kind: 'all' }} />,
        );

        fireEvent.click(screen.getByRole('radio', { name: 'Unread' }));
        act(() => visits.at(-1)?.onStart?.());

        expect(screen.getByRole('status').textContent).toBe('Loading…');
        expect(screen.queryByRole('list')).toBeNull();

        act(() => visits.at(-1)?.onFinish?.());

        expect(screen.queryByRole('status')).toBeNull();
    });
});
