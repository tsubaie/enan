import { expect, test } from './test';

test('Arabic turns the page right to left', async ({ page }) => {
    await page.goto('/tasks');
    await page.getByRole('button', { name: /Account/ }).click();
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

test('ADMIN-B19 HOME-B16 a phone list runs under the bar and ends above it, and adds from the list @phone', async ({
    page,
}) => {
    await page.goto('/');
    await expect(page.getByRole('banner').getByRole('button', { name: 'Search…', exact: true })).toBeVisible();
    await expect(page.getByRole('banner').getByRole('link', { name: 'Add task' })).toBeHidden();

    await page.goto('/tasks');
    await expect(page.getByRole('button', { name: 'Add task' })).toBeVisible();
    const bar = await page.getByRole('navigation').last().boundingBox();
    const list = page.locator('[data-entity-list]');
    const box = await list.boundingBox();
    const room = await list.evaluate((element) => parseFloat(getComputedStyle(element).paddingBottom));
    const foot = box!.y + box!.height;

    expect(foot).toBeGreaterThan(bar!.y + bar!.height);
    expect(foot - room).toBeLessThanOrEqual(bar!.y);
});

for (const locale of ['en', 'ar', 'en @phone', 'ar @phone']) {
    test(`SEARCH-B24 U01 U04 U09 search palette keyboard and touch in ${locale}`, async ({ page, isMobile }) => {
        await page.goto('/tasks');
        if (locale.startsWith('ar')) {
            await page.getByRole('button', { name: /Account/ }).click();
            await page.getByRole('radio', { name: 'العربية' }).click();
            await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
        }
        const launcher = page
            .getByRole('banner')
            .getByRole('button', { name: locale.startsWith('ar') ? 'بحث…' : 'Search…', exact: true });
        const url = page.url();
        // The shortcut is heard once the page is drawn, which is later than its load event.
        await expect(launcher).toBeVisible();
        if (isMobile) await launcher.tap();
        else await page.keyboard.press('Control+k');
        const input = page.getByRole('dialog').getByRole('searchbox');
        await expect(input).toBeFocused();
        await input.fill('Q3');
        await expect(page).toHaveURL(url);
        await input.press('Escape');
        await expect(input).not.toBeVisible();
        if (!isMobile) {
            await page.keyboard.press('Meta+k');
            await expect(input).toBeFocused();
            await expect(input).toHaveValue('');
        }
    });
}
