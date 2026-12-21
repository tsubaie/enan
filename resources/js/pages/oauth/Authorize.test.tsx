import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Authorize from './Authorize';

vi.mock('@inertiajs/react', async () => {
    const mock = await import('@/testing/inertia');
    return {
        ...mock,
        Head: () => null,
        usePage: () => ({
            url: '/oauth/consent/handle-123',
            props: {
                name: 'Executive Office',
                user: { name: 'Nadia' },
            },
            flash: {},
        }),
    };
});

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
    server.flash = {};
});
afterEach(cleanup);

describe('oauth/Authorize', () => {
    it('MCP-I02: renders unverified client notice, data-leaves notice, offline notice, and allows scope/domain narrowing', () => {
        renderWithMessages(
            <Authorize
                handle="handle-123"
                client={{
                    name: 'Claude Web',
                    type: 'hosted',
                    redirect_uri: 'https://claude.ai/api/mcp/auth_callback',
                    unverified: true,
                }}
                resource="https://enan.example/mcp"
                requested_scopes={['enan.read', 'enan.write', 'offline_access']}
                eligible_scopes={['enan.read', 'enan.write', 'offline_access']}
                default_selected_scopes={['enan.read', 'offline_access']}
                available_domains={['workspace', 'tasks', 'notes']}
                expires_at="2026-12-21T12:00:00Z"
            />,
        );

        expect(screen.getByText('Connect remote client')).toBeTruthy();
        expect(screen.getByText('Claude Web')).toBeTruthy();
        expect(screen.getByText('https://claude.ai/api/mcp/auth_callback')).toBeTruthy();
        expect(screen.getByText(/not verified by Enan/i)).toBeTruthy();
        expect(screen.getByText(/will be sent to this external client/i)).toBeTruthy();
        expect(screen.getByText(/Signing out of your browser does not revoke it/i)).toBeTruthy();

        const checkboxes = screen.getAllByRole<HTMLInputElement>('checkbox');
        // Optional write scope defaults off; read & offline_access default on.
        const readBox = checkboxes.find((box) => box.value === 'enan.read')!;
        const writeBox = checkboxes.find((box) => box.value === 'enan.write')!;
        const notesDomainBox = checkboxes.find((box) => box.value === 'notes')!;

        expect(readBox.checked).toBe(true);
        expect(writeBox.checked).toBe(false);
        expect(notesDomainBox.checked).toBe(true);

        // Uncheck notes domain and check allow button remains enabled.
        fireEvent.click(notesDomainBox);
        expect(notesDomainBox.checked).toBe(false);

        const allowButton = screen.getByRole<HTMLButtonElement>('button', { name: 'Allow access' });
        expect(allowButton.disabled).toBe(false);

        // Unchecking enan.read disables Allow access.
        fireEvent.click(readBox);
        expect(allowButton.disabled).toBe(true);
    });
});
