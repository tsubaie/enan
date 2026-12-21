import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Approval from './Approval';

const pageState = vi.hoisted(() => ({
    flash: {} as Record<string, unknown>,
}));

vi.mock('@inertiajs/react', async () => {
    const mock = await import('@/testing/inertia');
    return {
        ...mock,
        Head: () => null,
        usePage: () => ({
            url: '/mcp/approvals/tok-1',
            props: {},
            flash: pageState.flash,
        }),
    };
});

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
    server.flash = {};
    pageState.flash = {};
});
afterEach(cleanup);

describe('mcp/Approval', () => {
    it('MCP-I06: previews sensitive action effects and posts approval to the review endpoint', () => {
        renderWithMessages(
            <Approval
                approval={{
                    token: 'tok-1',
                    tool: 'tasks_delete',
                    client_name: 'Claude Code',
                    state: 'pending',
                    expires_at: '2026-12-21T12:10:00Z',
                    expired: false,
                    review: {
                        tool: 'tasks_delete',
                        title: 'Move task to trash',
                        summary: 'Task "Review JV contract" will be moved to trash.',
                        effects: ['Soft-deletes the task and records an audit entry.'],
                        browser_executes: false,
                    },
                }}
            />,
        );

        expect(screen.getByText('Review requested action')).toBeTruthy();
        expect(screen.getByText('Claude Code')).toBeTruthy();
        expect(screen.getByText('tasks_delete')).toBeTruthy();
        expect(screen.getByText('Move task to trash')).toBeTruthy();
        expect(screen.getByText('Soft-deletes the task and records an audit entry.')).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: 'Approve action' }));
        expect(posted).toHaveBeenCalledTimes(1);
        expect(posted.mock.calls[0][0]).toBe('/mcp/approvals/tok-1');
    });

    it('MCP-I08: shows flashed one-time temporary password only in the browser after users_create approval', () => {
        pageState.flash = {
            created_user: {
                id: 'u-1',
                name: 'Browser Created User',
                email: 'browser.created@office.sa',
                temporary_password: 'one-time-temp-secret',
            },
        };

        renderWithMessages(
            <Approval
                approval={{
                    token: 'tok-2',
                    tool: 'users_create',
                    client_name: 'Claude Web',
                    state: 'consumed',
                    expires_at: '2026-12-21T12:10:00Z',
                    expired: false,
                    review: null,
                }}
            />,
        );

        expect(screen.getByText(/never sent to your connected client/i)).toBeTruthy();
        expect(screen.getByText(/one-time-temp-secret/)).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Approve action' })).toBeNull();
    });
});
