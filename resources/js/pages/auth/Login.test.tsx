import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import ar from '../../../lang/ar.json';
import en from '../../../lang/en.json';
import { posted, server } from '@/testing/inertia';

import Login from './Login';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
    usePage: () => ({ url: '/login', props: {}, flash: server.flash }),
}));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
    server.flash = {};
});
afterEach(cleanup);

function renderLogin(locale: 'en' | 'ar') {
    const messages = locale === 'ar' ? ar : en;

    return render(
        <IntlProvider locale={locale} messages={messages} timeZone="UTC">
            <Login methods={['password', 'code']} recovery={false} />
        </IntlProvider>,
    );
}

describe('Login error mapping', () => {
    it.each([
        ['en', en.errors.rate_limited, en.auth.credentialsWrong, en.auth.emailInvalid],
        ['ar', ar.errors.rate_limited, ar.auth.credentialsWrong, ar.auth.emailInvalid],
    ] as const)(
        'maps rate_limited, credentials_wrong, and invalid email in %s',
        (locale, rateLimited, credentialsWrong, emailInvalid) => {
            const messages = locale === 'ar' ? ar : en;

            server.errors = { email: 'rate_limited' };
            renderLogin(locale);
            fireEvent.input(screen.getByLabelText(messages.auth.email), { target: { value: 'ada@example.com' } });
            fireEvent.input(screen.getByLabelText(messages.auth.password), { target: { value: 'correct horse' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.login }));
            expect(screen.getByText(rateLimited)).toBeTruthy();

            cleanup();
            server.errors = { email: 'credentials_wrong' };
            renderLogin(locale);
            fireEvent.input(screen.getByLabelText(messages.auth.email), { target: { value: 'ada@example.com' } });
            fireEvent.input(screen.getByLabelText(messages.auth.password), { target: { value: 'wrong' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.login }));
            expect(screen.getByText(credentialsWrong)).toBeTruthy();

            cleanup();
            server.errors = { email: 'The email field must be a valid email address.' };
            renderLogin(locale);
            fireEvent.input(screen.getByLabelText(messages.auth.email), { target: { value: 'ada@example.com' } });
            fireEvent.input(screen.getByLabelText(messages.auth.password), { target: { value: 'wrong' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.login }));
            expect(screen.getByText(emailInvalid)).toBeTruthy();
        },
    );
});
