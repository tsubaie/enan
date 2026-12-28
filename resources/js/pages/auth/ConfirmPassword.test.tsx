import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import ar from '../../../lang/ar.json';
import en from '../../../lang/en.json';
import { posted, server } from '@/testing/inertia';

import ConfirmPassword from './ConfirmPassword';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
}));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

describe('ConfirmPassword', () => {
    it.each([
        ['en', en],
        ['ar', ar],
    ] as const)(
        'submits password, maps current_wrong and rate_limited, and links cancel to /account in %s',
        (locale, messages) => {
            server.errors = { password: 'current_wrong' };
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <ConfirmPassword />
                </IntlProvider>,
            );

            expect(screen.getByRole('link', { name: messages.common.cancel }).getAttribute('href')).toBe('/account');
            fireEvent.input(screen.getByLabelText(messages.auth.password), { target: { value: 'wrong' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.confirmPasswordSubmit }));
            expect(posted).toHaveBeenCalledWith('/confirm-password', { password: 'wrong' });
            expect(screen.getByText(messages.auth.confirmPasswordWrong)).toBeTruthy();

            cleanup();
            server.errors = { password: 'rate_limited' };
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <ConfirmPassword />
                </IntlProvider>,
            );
            fireEvent.input(screen.getByLabelText(messages.auth.password), { target: { value: 'wrong' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.confirmPasswordSubmit }));
            expect(screen.getByText(messages.errors.rate_limited)).toBeTruthy();
        },
    );
});
