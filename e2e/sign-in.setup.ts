import { expect, test as setup } from '@playwright/test';

// The first administrator, made by the image's seeding from ADMIN_EMAIL (scripts/build/e2e-image.sh),
// signs in once with a password; every journey starts from that session.
setup('the administrator signs in with a password', async ({ page }) => {
    const email = process.env.E2E_EMAIL;
    const password = process.env.E2E_PASSWORD;
    if (!email || !password) {
        throw new Error('Set E2E_EMAIL and E2E_PASSWORD, or run scripts/build/e2e-image.sh <image>.');
    }

    await page.goto('/login');
    await page.getByLabel('Email address').fill(email);
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Sign in' }).click();

    await expect(page).toHaveURL('/');
    await page.context().storageState({ path: 'e2e/.auth/admin.json' });
});
