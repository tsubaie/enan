import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import ar from '../../../lang/ar.json';
import en from '../../../lang/en.json';
import { posted, server } from '@/testing/inertia';

import TwoFactorChallenge from './TwoFactorChallenge';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
}));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

describe('TwoFactorChallenge', () => {
    it.each([
        ['en', en],
        ['ar', ar],
    ] as const)(
        'keeps LTR text input for leading zeroes and recovery codes, maps errors, and links only back to login in %s',
        (locale, messages) => {
            server.errors = { code: 'code_wrong' };
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <TwoFactorChallenge />
                </IntlProvider>,
            );

            const input = screen.getByLabelText(messages.auth.twoFactorCode) as HTMLInputElement;
            expect(input.type).toBe('text');
            expect(input.getAttribute('dir')).toBe('ltr');

            fireEvent.input(input, { target: { value: ' 012345 ' } });
            fireEvent.click(screen.getByRole('button', { name: messages.auth.twoFactorSubmit }));
            expect(posted).toHaveBeenCalledWith('/two-factor-challenge', { code: '012345' });
            expect(screen.getByText(messages.auth.twoFactorWrong)).toBeTruthy();

            const backLink = screen.getByRole('link', { name: messages.auth.twoFactorBackToLogin });
            expect(backLink.getAttribute('href')).toBe('/login');
            // Never offers an email code or Google bypass on the challenge screen.
            expect(screen.queryByText(messages.auth.codeLink)).toBeNull();
            expect(screen.queryByText(messages.auth.googleLink)).toBeNull();
        },
    );
});
