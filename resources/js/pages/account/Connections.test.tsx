import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Connections from './Connections';

vi.mock('@inertiajs/react', async () => {
    const mock = await import('@/testing/inertia');
    return {
        ...mock,
        Head: () => null,
        usePage: () => ({
            url: '/account/connections',
            props: {
                timezone: 'UTC',
                locale: 'en',
                numerals: 'western',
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

describe('account/Connections', () => {
    it('MCP-I03: lists connected apps with scopes and posts disconnect to the grant endpoint', () => {
        renderWithMessages(
            <Connections
                mcp_enabled={true}
                connections={[
                    {
                        id: 'grant-1',
                        client_name: 'Claude Desktop',
                        client_type: 'hosted',
                        scopes: ['enan.read', 'enan.write', 'offline_access'],
                        selected_domains: ['workspace', 'tasks'],
                        consented_at: '2026-12-20T10:00:00Z',
                        expires_at: '2027-01-19T10:00:00Z',
                        last_used_at: null,
                        offline_access: true,
                    },
                ]}
            />,
        );

        expect(screen.getByText('Connected apps')).toBeTruthy();
        expect(screen.getByText('Claude Desktop')).toBeTruthy();
        expect(screen.getByText('enan.read')).toBeTruthy();
        expect(screen.getByText('enan.write')).toBeTruthy();
        expect(screen.getByText('Not used yet')).toBeTruthy();
        expect(screen.getByText(/disconnect and reconnect/i)).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
        expect(posted).toHaveBeenCalledExactlyOnceWith('/account/connections/grant-1', {});
    });

    it('MCP-I03: shows empty state when no connected apps exist', () => {
        renderWithMessages(<Connections mcp_enabled={true} connections={[]} />);

        expect(screen.getByText('No connected apps yet.')).toBeTruthy();
    });
});
