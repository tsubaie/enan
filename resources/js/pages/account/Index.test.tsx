import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { PasswordRow, Sessions } from './Index';

const send = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));
vi.mock('../admin/write', () => ({ useWrite: () => ({ send, pending: false }) }));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
    server.flash = {};
});
afterEach(cleanup);

describe('PasswordRow', () => {
    it('ACCT-B02: shows the ended-session count from the response flash after changing password', () => {
        server.flash = { sessions_ended: 2 };

        renderWithMessages(<PasswordRow connector={true} />);

        fireEvent.click(screen.getByRole('button', { name: 'Change password' }));
        fireEvent.input(screen.getByLabelText('Current password'), { target: { value: 'old-password-123' } });
        fireEvent.input(screen.getByLabelText('New password'), { target: { value: 'new-password-456' } });
        fireEvent.click(screen.getByRole('button', { name: 'Change password' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/account/password', {
            current: 'old-password-123',
            password: 'new-password-456',
        });
        expect(screen.getByRole('status').textContent).toContain('2');
        // MCP-B11: the new password left Claude connected, and this says where to end that.
        expect(screen.getByRole('link').getAttribute('href')).toBe('/account/connections');
    });
});

describe('Sessions', () => {
    const browser = {
        id: 'here',
        ip_address: null,
        user_agent: 'Firefox',
        last_activity: '2026-12-30T08:00:00Z',
        current: true,
    };

    it('MOBILE-B13: lists phones beside browsers, and signs one out', () => {
        const phone = { id: 7, name: 'iPhone 17', last_used_at: null, signed_in_at: '2026-12-30T08:00:00Z' };
        renderWithMessages(<Sessions sessions={[browser]} phones={[phone]} />);

        expect(screen.getByText('iPhone 17')).toBeTruthy();
        expect(screen.getByText(/with no connection/)).toBeTruthy();
        expect(screen.getByRole('button', { name: 'Sign out everywhere else' })).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));

        expect(send).toHaveBeenCalledExactlyOnceWith({ url: '/account/phones/7', method: 'delete' });
    });

    it('MOBILE-B13: without a phone, says nothing of phones', () => {
        renderWithMessages(<Sessions sessions={[browser]} phones={[]} />);

        expect(screen.queryByText(/with no connection/)).toBeNull();
        expect(screen.getByText('This is the only signed-in device.')).toBeTruthy();
    });
});
