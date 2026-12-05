import { cleanup, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { MethodRow } from './SignIn';

const visit = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit, reload: () => {}, get: () => {} },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

beforeEach(() => visit.mockReset());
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
