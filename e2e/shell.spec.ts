import { expect, test } from './test';

test('Arabic turns the page right to left', async ({ page }) => {
    await page.goto('/tasks');
    await page
        .getByRole('banner')
        .getByRole('button', { name: /Account/ })
        .click();
    await page.getByRole('radio', { name: 'العربية' }).click();

    await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
    await expect(page.locator('html')).toHaveAttribute('lang', 'ar');
    await expect(page.getByRole('heading', { name: 'المهام', level: 1 })).toBeVisible();
});

test('the phone bar reaches the pages under More @phone', async ({ page }) => {
    await page.goto('/');
    const bar = page.getByRole('navigation').last();
    for (const name of ['Home', 'Tasks', 'Notes', 'KPIs']) {
        await expect(bar.getByRole('link', { name })).toBeVisible();
    }

    await bar.getByRole('button', { name: 'More' }).click();
    await page.getByRole('dialog', { name: 'More' }).getByRole('link', { name: 'People' }).click();
    await expect(page).toHaveURL('/people');
    await expect(page.getByRole('heading', { name: 'People', level: 1 })).toBeVisible();
});
