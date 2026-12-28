import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import ar from '../../../lang/ar.json';
import en from '../../../lang/en.json';
import { posted, server } from '@/testing/inertia';

import TwoFactor from './TwoFactor';

vi.mock('@inertiajs/react', async () => ({
    ...(await import('@/testing/inertia')),
    Head: () => null,
}));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

describe('Account TwoFactor page', () => {
    it.each([
        ['en', en],
        ['ar', ar],
    ] as const)(
        'renders setup confirmation, recovery codes, connected apps link, and code-gated disable in %s',
        (locale, messages) => {
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <TwoFactor
                        enabled={false}
                        can_enroll={true}
                        setup={{ qr_code_svg: '<svg data-testid="qr"></svg>', secret: 'BASE32KEY' }}
                        recovery_codes={null}
                        recovery_codes_remaining={null}
                    />
                </IntlProvider>,
            );

            expect(screen.getByText('BASE32KEY')).toBeTruthy();
            fireEvent.input(screen.getByLabelText(messages.account.twoFactorConfirmLabel), {
                target: { value: '042918' },
            });
            fireEvent.click(screen.getByRole('button', { name: messages.account.twoFactorConfirmAction }));
            expect(posted).toHaveBeenCalledWith('/account/two-factor/confirm', { code: '042918' });

            cleanup();
            posted.mockReset();
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <TwoFactor
                        enabled={true}
                        can_enroll={true}
                        connector={true}
                        setup={null}
                        recovery_codes={['ABCD-1234', 'EFGH-5678']}
                        recovery_codes_remaining={2}
                    />
                </IntlProvider>,
            );

            expect(screen.getByText('ABCD-1234')).toBeTruthy();
            expect(screen.getByText(messages.account.twoFactorRegenerateWarning)).toBeTruthy();
            expect(screen.getByRole('link', { name: messages.mcp.connectionsLink }).getAttribute('href')).toBe(
                '/account/connections',
            );

            fireEvent.click(screen.getByRole('button', { name: messages.account.twoFactorRegenerate }));
            expect(posted).toHaveBeenCalledWith('/account/two-factor/recovery-codes', {});

            fireEvent.input(screen.getByLabelText(messages.account.twoFactorDisableCodeLabel), {
                target: { value: ' EFGH-5678 ' },
            });
            fireEvent.click(screen.getByRole('button', { name: messages.account.twoFactorDisable }));
            expect(posted).toHaveBeenCalledWith('/account/two-factor', { code: 'EFGH-5678' });

            cleanup();
            posted.mockReset();
            render(
                <IntlProvider locale={locale} messages={messages} timeZone="UTC">
                    <TwoFactor
                        enabled={true}
                        can_enroll={true}
                        connector={false}
                        setup={null}
                        recovery_codes={null}
                        recovery_codes_remaining={2}
                    />
                </IntlProvider>,
            );

            fireEvent.click(screen.getByRole('button', { name: messages.account.twoFactorRevealCodes }));
            expect(posted).toHaveBeenCalledWith('/account/two-factor/recovery-codes/reveal', {});
        },
    );
});
