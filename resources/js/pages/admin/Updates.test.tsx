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
    vi.restoreAllMocks();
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

const available = {
    state: 'available',
    running: null,
    candidate: { id: 'sha256:new', version: '2026.12.3' },
    started_at: null,
    finished_at: null,
    last_check_at: null,
    interval_seconds: 3600,
};

test('ADMIN-B79: long notes are folded until asked for, or until a link in them is reached', () => {
    // jsdom lays nothing out, so the heights are given.
    vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(400);
    const release_notes = {
        url: 'https://github.com/tsubaie/enan/releases',
        releases: [{ version: '2026.12.3', published_at: null, html: '<a href="https://github.com">a change</a>' }],
        truncated: false,
    };
    renderWithMessages(<Updates update={{ ...available, release_notes } as never} history={[]} />);

    expect(screen.getByText('a change')).toBeTruthy();
    const toggle = screen.getByRole('button', { name: 'Show full release notes' });
    fireEvent.click(toggle);
    expect(screen.getByRole('button', { name: 'Show less' }).getAttribute('aria-expanded')).toBe('true');

    fireEvent.click(screen.getByRole('button', { name: 'Show less' }));
    fireEvent.focus(screen.getByRole('link', { name: 'a change' }));
    expect(screen.getByRole('button', { name: 'Show less' })).toBeTruthy();
});

test('ADMIN-B79: notes that fit have no button to open them', () => {
    const release_notes = { url: 'https://github.com/tsubaie/enan/releases', commits: ['fix: one'], truncated: false };
    renderWithMessages(<Updates update={{ ...available, release_notes } as never} history={[]} />);

    expect(screen.getByText('fix: one')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Show full release notes' })).toBeNull();
});

test('ADMIN-B79: missing notes are said plainly, with the way to GitHub', () => {
    const release_notes = { url: 'https://github.com/tsubaie/enan/releases', truncated: false };
    renderWithMessages(<Updates update={{ ...available, release_notes } as never} history={[]} />);

    expect(screen.getByText('Release notes unavailable.')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'View on GitHub' }).getAttribute('href')).toBe(release_notes.url);
    expect(screen.getByRole('button', { name: 'Install now' })).toBeTruthy();
});
