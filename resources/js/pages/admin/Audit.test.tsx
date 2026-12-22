import { cleanup, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AuditList } from './Audit';

const visit = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit, reload: () => {}, get: () => {} },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

beforeEach(() => visit.mockReset());
afterEach(cleanup);

const entry = { id: '1', actor: 'Amal', at: '2026-12-05T09:00:00Z', reason: null, details: null };

test('ADMIN-B43: entries are grouped by day and said in words', () => {
    renderWithMessages(
        <AuditList
            today="2026-12-05"
            timezone="UTC"
            entries={[
                { ...entry, action: 'task.completed', details: { title: 'Call the bank' } },
                {
                    ...entry,
                    id: '2',
                    at: '2026-12-04T09:00:00Z',
                    action: 'setting.updated',
                    details: { key: 'workspace.timezone' },
                },
                { ...entry, id: '3', at: '2026-11-20T09:00:00Z', action: 'task.frobbed' },
                { ...entry, id: '4', at: '2026-11-19T09:00:00Z', action: 'task.priority_changed' },
            ]}
        />,
    );

    expect(screen.getByRole('region', { name: 'Today' }).textContent).toContain('Completed task Call the bank');
    expect(screen.getByRole('region', { name: 'Yesterday' }).textContent).toContain('Edited setting Time zone');
    expect(screen.getByRole('region', { name: 'Nov 20, 2026' }).textContent).toContain('frobbed task');
    // A change the original has no word for is said as the record's history says it.
    expect(screen.getByRole('region', { name: 'Nov 19, 2026' }).textContent).toContain('Priority changed task');
});

test('ADMIN-B72: a sign-in says how, and a failed one shows the address that was tried', () => {
    renderWithMessages(
        <AuditList
            today="2026-12-05"
            timezone="UTC"
            entries={[
                { ...entry, action: 'session.signed_in', details: { method: 'code' } },
                {
                    ...entry,
                    id: '2',
                    actor: null,
                    action: 'session.sign_in_failed',
                    details: { method: 'password', email: 'who@example.com' },
                },
            ]}
        />,
    );

    expect(screen.getByText('Signed in with an emailed code')).toBeTruthy();
    expect(screen.getByText('Failed sign-in with a password')).toBeTruthy();
    expect(screen.getByText('who@example.com')).toBeTruthy();
});

test('ADMIN-B43: a run of reorders by one person is one line with its count', () => {
    renderWithMessages(
        <AuditList
            today="2026-12-05"
            timezone="UTC"
            entries={[
                { ...entry, action: 'task.subtasks_reordered' },
                { ...entry, id: '2', action: 'task.subtasks_reordered' },
            ]}
        />,
    );

    expect(screen.getAllByRole('listitem')).toHaveLength(1);
    expect(screen.getByText('Reordered task (2 items)')).toBeTruthy();
});

test('ADMIN-B71: before and after diffs render for added, edited, and deleted values', () => {
    renderWithMessages(
        <AuditList
            today="2026-12-05"
            timezone="UTC"
            entries={[
                {
                    ...entry,
                    id: '1',
                    action: 'task.title_changed',
                    details: { name: 'New title', changes: { title: { from: 'Old title', to: 'New title' } } },
                },
                {
                    ...entry,
                    id: '2',
                    action: 'objective.created',
                    details: { name: 'Growth', changes: { name: { to: 'Growth' } } },
                },
                {
                    ...entry,
                    id: '3',
                    action: 'task.deleted',
                    details: { name: 'Draft', changes: { title: { from: 'Draft' } } },
                },
            ]}
        />,
    );

    expect(screen.getByText('Old title')).toBeTruthy();
    expect(screen.getAllByText('New title').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Growth').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Draft').length).toBeGreaterThanOrEqual(1);
});

test('MCP-B21: a change made through a connected app names it beside the member', () => {
    renderWithMessages(
        <AuditList
            today="2026-12-05"
            timezone="UTC"
            entries={[
                { ...entry, action: 'task.completed', via: 'Claude' },
                { ...entry, id: '2', action: 'note.archived', via: null },
            ]}
        />,
    );
    const [through, direct] = screen.getAllByRole('listitem');

    expect(through?.textContent).toContain('Amal · via Claude');
    expect(direct?.textContent).not.toContain('via');
});
