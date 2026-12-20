import { cleanup, fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import * as inertia from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import SignIn, { GoogleClientSection, type GoogleStatus, MethodRow } from './SignIn';

const visit = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
    router: { visit, reload: () => {}, get: () => {} },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

beforeEach(() => {
    visit.mockReset();
    inertia.posted.mockReset();
    inertia.server.errors = {};
});
afterEach(cleanup);

const available = { password: true, code: true, google: false, passkey: false };

test('ADMIN-B64: the only way in that is on cannot be turned off, and says why', () => {
    renderWithMessages(
        <MethodRow
            method="password"
            status={{ chosen: ['password'], available, enabled: ['password'] }}
            disabled={false}
            onChange={() => {}}
        />,
    );

    expect(screen.getByRole('checkbox').getAttribute('aria-disabled')).toBe('true');
    expect(screen.getByText(/only way in that is on/)).toBeTruthy();
});

test('ADMIN-B64: a code cannot be offered until mail is set up, and the row leads there', () => {
    renderWithMessages(
        <MethodRow
            method="code"
            status={{ chosen: ['password'], available: { ...available, code: false }, enabled: ['password'] }}
            disabled={false}
            onChange={() => {}}
        />,
    );

    expect(screen.getByRole('link', { name: 'Set up email first' }).getAttribute('href')).toBe('/admin/mail');
});

test('ADMIN-B65: Google cannot be ticked while the server has no Google client', () => {
    renderWithMessages(
        <MethodRow
            method="google"
            status={{ chosen: ['password', 'google'], available, enabled: ['password'] }}
            disabled={false}
            onChange={() => {}}
        />,
    );

    expect(screen.getByRole('checkbox').getAttribute('aria-checked')).toBe('false');
    expect(screen.getByText('Set up the Google client below first.')).toBeTruthy();
});

test('ADMIN-B65: Google client form submits credentials, keeps saved confirmation across prop update, and hides remove when none is saved', () => {
    function Harness() {
        const [google, setGoogle] = useState<GoogleStatus>({ source: 'none', client_id: null, has_secret: false });
        return (
            <>
                <SignIn
                    methods={{ chosen: ['password'], available, enabled: ['password'] }}
                    google={google}
                    google_redirect="https://office.example/auth/google/callback"
                />
                <button
                    type="button"
                    onClick={() => setGoogle({ source: 'saved', client_id: 'client-123', has_secret: true })}
                >
                    reload-props
                </button>
            </>
        );
    }

    renderWithMessages(<Harness />);

    expect(screen.getByText('Not set up')).toBeTruthy();
    expect(screen.getByText('https://office.example/auth/google/callback')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove saved client' })).toBeNull();

    fireEvent.change(screen.getByLabelText('Client ID'), { target: { value: 'client-123' } });
    fireEvent.change(screen.getByLabelText('Client secret'), { target: { value: 'secret-456' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));

    expect(inertia.posted).toHaveBeenCalledWith('/admin/signin/google', {
        client_id: 'client-123',
        client_secret: 'secret-456',
    });

    // Inertia delivers the updated `saved` prop after redirect back; the Saved status stays visible.
    fireEvent.click(screen.getByRole('button', { name: 'reload-props' }));
    expect(screen.getByRole('status').textContent).toBe('Saved');
});

test('ADMIN-B65: a saved Google client shows secret-kept hint and can be removed', () => {
    renderWithMessages(
        <GoogleClientSection
            status={{ source: 'saved', client_id: 'saved-id', has_secret: true }}
            redirectUri="https://office.example/auth/google/callback"
        />,
    );

    expect(screen.getByText('Set up here')).toBeTruthy();
    expect(screen.getByText(/Leave this empty to keep it/)).toBeTruthy();
    expect((screen.getByLabelText('Client secret') as HTMLInputElement).required).toBe(false);

    fireEvent.click(screen.getByRole('button', { name: 'Remove saved client' }));

    expect(visit).toHaveBeenCalledWith('/admin/signin/google', expect.objectContaining({ method: 'delete' }));
});

test('ADMIN-B65: an unreadable saved Google client alerts the administrator', () => {
    renderWithMessages(
        <GoogleClientSection
            status={{ source: 'saved', client_id: null, has_secret: false }}
            redirectUri="https://office.example/auth/google/callback"
        />,
    );

    expect(screen.getByRole('alert').textContent).toContain('APP_KEY');
    expect((screen.getByLabelText('Client secret') as HTMLInputElement).required).toBe(true);
});
