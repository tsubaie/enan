import { cleanup, fireEvent, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { JobRow, kindInWords, QueueCounts } from './Jobs';

const visit = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit, reload: () => {}, get: () => {} },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

beforeEach(() => visit.mockReset());
afterEach(cleanup);

const job = { id: '7', kind: 'CreateBackup', at: '2026-12-01T10:00:00Z', error: null };

test('ADMIN-B43: a job kind is shown in words', () => {
    expect(kindInWords('CreateBackup')).toBe('Create Backup');
    expect(kindInWords('system.backup')).toBe('system backup');
});

test('ADMIN-B15: a failed job shows its error and can be retried', () => {
    renderWithMessages(
        <ul>
            <JobRow job={{ ...job, state: 'failed', error: 'disk full' }} />
        </ul>,
    );

    expect(screen.getByText('disk full')).toBeTruthy();
    expect(screen.getByText('Failed')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(visit).toHaveBeenCalledWith('/admin/jobs/7/retry', expect.objectContaining({ method: 'post' }));
});

test('ADMIN-B15: the queue shows how many jobs wait, wait out a delay and run', () => {
    renderWithMessages(<QueueCounts counts={{ pending: 3, delayed: 1, running: 2 }} />);

    const figure = (label: string) => screen.getByText(label).nextElementSibling?.textContent;
    expect(figure('Queued')).toBe('3');
    expect(figure('Delayed')).toBe('1');
    expect(figure('Running')).toBe('2');
});
