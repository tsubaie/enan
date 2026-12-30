import { expect, test } from './test';

const callback = 'http://localhost:53682/callback';

// Inertia leaves for another site by way of a 409, which the browser logs.
test.use({ expectedError: /status of 409 \(Conflict\)/u });

test('MCP-B05, MCP-B12: a member connects Claude and disconnects it', async ({ page, request }) => {
    const registered = await request.post('/oauth/register', {
        data: { client_name: 'Claude Code', redirect_uris: [callback] },
    });
    const { client_id } = (await registered.json()) as { client_id: string };
    // The example pair of RFC 7636, appendix B.
    const asked = new URLSearchParams({
        client_id,
        redirect_uri: callback,
        response_type: 'code',
        code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
        code_challenge_method: 'S256',
        state: 'from-claude',
    });
    await page.route(`${callback}?*`, (route) => route.fulfill({ body: 'Back in Claude' }));

    await page.goto(`/oauth/authorize?${asked}`);
    await expect(page.getByRole('heading', { name: 'Connect Claude Code to Enan?' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Only reading' })).toBeVisible();
    await page.getByRole('button', { name: 'Allow', exact: true }).click();

    await page.waitForURL(`${callback}?*`);
    const answer = new URL(page.url()).searchParams;
    expect(answer.get('state')).toBe('from-claude');
    const exchanged = await request.post('/oauth/token', {
        form: {
            grant_type: 'authorization_code',
            client_id,
            code: answer.get('code') ?? '',
            redirect_uri: callback,
            code_verifier: 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk',
        },
    });
    expect(exchanged.ok()).toBe(true);

    await page.goto('/account');
    await page.getByRole('link', { name: 'Connect Claude, or disconnect it' }).click();
    const connection = page.getByRole('listitem').filter({ hasText: 'Claude Code' });
    await expect(connection.getByText('Reads and makes changes')).toBeVisible();
    await connection.getByRole('button', { name: 'Disconnect' }).click();
    await expect(page.getByText('No connected apps yet.')).toBeVisible();
});
