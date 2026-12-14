import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';
import Updates, { UpdateHistory } from './Updates';
import { CreateBackup } from './CreateBackup';

const visit = vi.hoisted(() => vi.fn());
const reload = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    router: { visit, reload },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

test('ADMIN-B77: requests and confirmed results are distinct, with older events available on demand', () => {
    const image = { id: 'sha256:123456789abcd', version: '2.0' };
    const at = '2026-12-14T11:00:00Z';
    renderWithMessages(
        <UpdateHistory
            history={[
                { at, event: 'updated', actor: null, image },
                { at, event: 'requested', actor: 'Reem', image },
                ...Array.from({ length: 8 }, () => ({ at, event: 'rolled_back' as const, actor: null, image })),
                { at, event: 'backup_failed', actor: null, image },
            ]}
        />,
    );
    expect(screen.getByRole('table', { name: 'Update history' })).toBeTruthy();
    expect(screen.getByText('Reem')).toBeTruthy();
    expect(screen.getByText('Install requested')).toBeTruthy();
    expect(screen.getByText('Installed')).toBeTruthy();
    expect(screen.queryByText('Backup failed')).toBeNull();
    fireEvent.click(screen.getByRole('button'));
    expect(screen.getByText('Backup failed')).toBeTruthy();
});

test('ADMIN-B77: an empty history does not claim any installations', () => {
    renderWithMessages(<UpdateHistory history={[]} />);
    expect(screen.getByText('No updates recorded yet.')).toBeTruthy();
});

test('ADMIN-B12: the shared backup action posts a creation request', () => {
    renderWithMessages(<CreateBackup />);
    fireEvent.click(screen.getByRole('button', { name: 'Create backup' }));
    expect(visit).toHaveBeenCalledWith('/admin/backups', expect.objectContaining({ method: 'post' }));
});

test('ADMIN-B77: the history reloads once for each finished update, not on every poll', async () => {
    vi.useFakeTimers();
    const status = {
        state: 'updating',
        running: null,
        candidate: null,
        started_at: null,
        finished_at: null,
        last_check_at: null,
        interval_seconds: 3600,
    };
    const finished = { ...status, finished_at: '2026-12-14T11:00:00Z' };
    vi.stubGlobal(
        'fetch',
        vi.fn(async () => ({ ok: true, json: async () => finished })),
    );
    renderWithMessages(<Updates update={status as never} history={[]} />);

    for (let poll = 0; poll < 3; poll++) {
        await act(async () => {
            await vi.advanceTimersByTimeAsync(1500);
        });
    }

    expect(reload).toHaveBeenCalledTimes(1);
    expect(reload).toHaveBeenCalledWith({ only: ['history'] });
});
