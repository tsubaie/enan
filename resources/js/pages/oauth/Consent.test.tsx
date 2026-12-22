import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Consent from './Consent';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
    usePage: () => ({ props: { user: { name: 'Nadia' } } }),
}));

beforeEach(() => posted.mockReset());
afterEach(cleanup);

const consent = {
    handle: 'handle-1',
    client: 'Claude',
    destination: 'https://claude.ai/api/mcp/auth_callback',
    can_write: true,
    stays_connected: true,
};

describe('oauth/Consent', () => {
    it('MCP-B05: says who asks, where the answer goes and what it allows', () => {
        renderWithMessages(<Consent consent={consent} />);

        expect(screen.getByRole('heading', { name: 'Connect Claude to Enan?' })).toBeTruthy();
        expect(screen.getByText('Nadia')).toBeTruthy();
        expect(screen.getByText(consent.destination)).toBeTruthy();
        expect(screen.getByText(/chose this name itself/)).toBeTruthy();
        expect(screen.getByText(/Signing out of Enan does not disconnect it/)).toBeTruthy();
    });

    it.each([
        ['Allow', 'allow'],
        ['Only reading', 'read'],
        ["Don't allow", 'deny'],
    ])('MCP-B05: %s answers this request', (name, decision) => {
        renderWithMessages(<Consent consent={consent} />);
        fireEvent.click(screen.getByRole('button', { name }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/oauth/authorize', { handle: 'handle-1', decision });
        for (const button of screen.getAllByRole('button')) {
            expect((button as HTMLButtonElement).disabled).toBe(true);
        }
    });

    it('MCP-B20: says what may change, and offers no choice where only reading is asked', () => {
        const { unmount } = renderWithMessages(<Consent consent={consent} />);
        expect(screen.getByText(/Create and change tasks and notes/)).toBeTruthy();
        unmount();

        renderWithMessages(<Consent consent={{ ...consent, can_write: false }} />);
        expect(screen.getByText('It cannot change or delete anything.')).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Only reading' })).toBeNull();
    });

    it('MCP-B05: a request that cannot be answered says to start again', () => {
        renderWithMessages(<Consent consent={null} />);

        expect(screen.getByText(/Start again from Claude/)).toBeTruthy();
        expect(screen.queryByRole('button')).toBeNull();
    });
});
