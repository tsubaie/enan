import { expect, test } from './test';

const administration = [
    ['/admin', 'Administration'],
    ['/admin/settings', 'Workspace settings'],
    ['/admin/users', 'Members'],
    ['/admin/signin', 'Sign-in'],
    ['/admin/mail', 'Email'],
    ['/admin/tasks', 'Tasks'],
    ['/admin/notes', 'Notes'],
    ['/admin/objectives', 'Objectives and KPIs'],
    ['/admin/backups', 'Backups'],
    ['/admin/updates', 'Updates'],
    ['/admin/jobs', 'Jobs'],
    ['/admin/audit', 'Audit log'],
];

test('every Administration page opens', async ({ page }) => {
    for (const [path, heading] of administration) {
        await page.goto(path);
        await expect(page.getByRole('heading', { name: heading, level: 1 }), path).toBeVisible();
    }
});

test('Arabic turns the page right to left', async ({ page }) => {
    await page.goto('/tasks');
    await page.getByRole('banner').getByRole('radio', { name: 'العربية' }).click();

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
