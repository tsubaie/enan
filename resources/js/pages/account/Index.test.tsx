import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { PasswordRow } from './Index';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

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
