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

test('EP-B59 a sheet is pulled down to close, and short pages can bounce @phone', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('navigation').last().getByRole('button', { name: 'More' }).click();
    const sheet = page.getByRole('dialog', { name: 'More' });
    const box = (await sheet.boundingBox())!;
    const finger = await page.context().newCDPSession(page);
    const x = box.x + box.width / 2;
    const drag = async (distance: number) => {
        await finger.send('Input.dispatchTouchEvent', {
            type: 'touchStart',
            touchPoints: [{ x, y: box.y + 20 }],
        });
        for (let step = 1; step <= 10; step++) {
            await finger.send('Input.dispatchTouchEvent', {
                type: 'touchMove',
                touchPoints: [{ x, y: box.y + 20 + (distance * step) / 10 }],
            });
            await page.waitForTimeout(30);
        }
        await finger.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    };

    await drag(40);
    await expect(sheet).toBeVisible();
    await expect.poll(async () => (await sheet.boundingBox())!.y).toBe(box.y);

    await drag(260);
    await expect(sheet).toBeHidden();

    await page.goto('/people');
    const list = page.locator('[data-entity-list]');
    await expect(list).toBeVisible();
    expect(await list.evaluate((element) => element.scrollHeight - element.clientHeight)).toBeGreaterThan(0);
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
