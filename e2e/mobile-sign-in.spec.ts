import { expect, test } from './test';

// Inertia leaves for the app by way of a 409, which the browser logs, and this browser has no app to open.
test.use({ expectedError: /status of 409 \(Conflict\)|enan:\/\//u });

test('MOBILE-B07, MOBILE-B09: a member continues to the app, which gets a token', async ({
    page,
    playwright,
    baseURL,
}) => {
    // The example pair of RFC 7636, appendix B.
    const asked = new URLSearchParams({
        code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
        code_challenge_method: 'S256',
        redirect_uri: 'enan://sign-in',
        state: 'from-the-app',
    });
    await page.goto(`/app/authorize?${asked}`);
    await expect(page.getByRole('heading', { name: 'Continue to the Enan app?' })).toBeVisible();

    const answered = page.waitForResponse((response) => response.request().method() === 'POST');
    await page.getByRole('button', { name: 'Continue', exact: true }).click();
    const answer = new URL((await answered).headers()['x-inertia-location'] ?? '');
    expect(answer.searchParams.get('state')).toBe('from-the-app');

    // The phone is its own client: it has none of the browser's cookies.
    const phone = await playwright.request.newContext({ baseURL, storageState: { cookies: [], origins: [] } });
    const exchanged = await phone.post('/api/v1/tokens', {
        data: {
            code: answer.searchParams.get('code'),
            code_verifier: 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk',
            device_name: 'Journey phone',
        },
    });
    const { token } = (await exchanged.json()) as { token: string };
    expect(token).toMatch(/^enan_/u);
    await phone.dispose();

    await page.goto('/account');
    await expect(page.getByText('Journey phone')).toBeVisible();
});
