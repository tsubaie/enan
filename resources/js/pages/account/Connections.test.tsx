import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Connections from './Connections';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
    usePage: () => ({ props: { timezone: 'UTC', locale: 'en', numerals: 'western' } }),
}));

beforeEach(() => posted.mockReset());
afterEach(cleanup);

const address = 'https://enan.example/mcp';

describe('account/Connections', () => {
    it('MCP-B12: lists a connected app and disconnects it', () => {
        const connection = {
            id: 'one',
            name: 'Claude',
            writes: true,
            connected_at: '2026-12-20T10:00:00Z',
            last_used_at: null,
        };
        const other = { ...connection, id: 'two', name: 'Claude Code', writes: false };
        renderWithMessages(<Connections address={address} connections={[connection, other]} />);

        expect(screen.getByText('Claude')).toBeTruthy();
        expect(screen.getAllByText(/Not used yet/)).toHaveLength(2);
        // MCP-B20: what each may do.
        expect(screen.getByText('Reads and makes changes')).toBeTruthy();
        expect(screen.getByText('Only reads')).toBeTruthy();

        fireEvent.click(screen.getAllByRole('button', { name: 'Disconnect' })[0]!);
        expect(posted).toHaveBeenCalledExactlyOnceWith('/account/connections/one', {});
    });

    it('MCP-B12: copies the address, and says so when it cannot', async () => {
        const writeText = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('refused'));
        Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
        renderWithMessages(<Connections address={address} connections={[]} />);
        const copy = screen.getAllByRole('button', { name: 'Copy' })[0]!;

        fireEvent.click(copy);
        expect(await screen.findByText('Copied')).toBeTruthy();
        expect(writeText).toHaveBeenCalledWith(address);

        fireEvent.click(copy);
        expect(await screen.findByText(/Copying failed/)).toBeTruthy();
    });

    it('MCP-B12: gives the command for Claude Code', () => {
        renderWithMessages(<Connections address={address} connections={[]} />);

        expect(screen.getByText('No connected apps yet.')).toBeTruthy();
        expect(screen.getByText(`claude mcp add --transport http enan ${address}`)).toBeTruthy();
    });
});
