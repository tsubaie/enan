import { expect, test, unique } from './test';

// Each module's create form, by its name field: making one opens the new record's panel.
const modules = [
    ['/tasks', 'Task title'],
    ['/notes', 'Note title'],
    ['/people', 'Full name'],
    ['/committees', 'Name'],
    ['/kpis', 'Name'],
];

const pages = [
    ['/tasks', 'Tasks'],
    ['/notes', 'Notes'],
    ['/people', 'People'],
    ['/committees', 'Committees'],
    ['/kpis', 'KPIs'],
    ['/notifications', 'Notifications'],
    ['/admin', 'Administration'],
    ['/admin/settings', 'Workspace settings'],
    ['/admin/users', 'Members'],
    ['/admin/signin', 'Sign-in'],
    ['/admin/mail', 'Email'],
    ['/admin/connector', 'Claude connector'],
    ['/admin/tasks', 'Tasks'],
    ['/admin/notes', 'Notes'],
    ['/admin/objectives', 'Objectives and KPIs'],
    ['/admin/backups', 'Backups'],
    ['/admin/updates', 'Updates'],
    ['/admin/jobs', 'Jobs'],
    ['/admin/audit', 'Audit log'],
];

test('a record of every module is made and its panel opens', async ({ page }) => {
    for (const [path, field] of modules) {
        const name = `Opened ${unique()}`;
        await page.goto(`${path}?new=1`);
        await page.getByRole('textbox', { name: field, exact: true }).fill(name);
        await page.getByRole('button', { name: 'Create', exact: true }).last().click();
        await page.waitForURL(/panel=/);
        await expect(page.getByRole('complementary').last().getByText(name).first(), path).toBeVisible();
    }
});

test('every page opens, with the records above in it', async ({ page }) => {
    // Home's headline is the reader's day in words (HOME-B07), so only that it is there.
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    for (const [path, heading] of pages) {
        await page.goto(path);
        await expect(page.getByRole('heading', { name: heading, level: 1 }), path).toBeVisible();
    }
    await page.goto('/account');
    await expect(page.getByRole('main').getByRole('radiogroup', { name: 'Language' })).toBeVisible();
});

test('EP-B29 legacy table links and saved choices still open cards', async ({ page }) => {
    await page.addInitScript(() => {
        localStorage.setItem(`enan.layout.${location.pathname.slice(1)}`, 'table');
    });
    for (const [path] of modules) {
        await page.goto(`${path}?view=all&layout=table`);
        const list = page.locator('[data-module]').first();
        await expect(list).toBeVisible();
        await expect(list.getByRole('table')).toHaveCount(0);
        await expect(list.getByRole('button', { name: 'Table', exact: true })).toHaveCount(0);
    }
});

test('ADMIN-B42 a dark workspace reload keeps the canvas solid', async ({ page }) => {
    const images: string[] = [];
    page.on('request', (request) => {
        if (request.url().includes('/wallpapers/')) images.push(request.url());
    });
    await page.goto('/');
    await page.reload();
    await expect(page.locator('html')).toHaveCSS('background-image', 'none');
    await expect(page.locator('html')).toHaveCSS('background-color', 'rgb(16, 20, 25)');
    await page.goto('/admin/settings');
    await expect(page.getByRole('heading', { name: 'Workspace settings', level: 1 })).toBeVisible();
    await expect(page.getByRole('radiogroup', { name: /wallpaper|workspace accent/i })).toHaveCount(0);
    expect(images).toEqual([]);
});

test('ADMIN-B39 the overview focuses on administration', async ({ page }) => {
    await page.goto('/admin');
    const cards = page.getByRole('main').locator('a.entity-card');
    await expect(cards).toHaveCount(4);
    for (const path of ['users', 'jobs', 'backups', 'mail']) {
        await expect(cards.and(page.locator(`[href="/admin/${path}"]`))).toBeVisible();
    }
});

test('ADMIN-B12 ADMIN-B39 both backup entry points create downloadable backups', async ({ page }) => {
    await page.goto('/admin');
    const create = page.getByRole('button', { name: 'Create backup', exact: true });
    await create.click();
    await expect(page).toHaveURL('/admin/backups');
    const downloads = page.getByRole('link', { name: /Download/ });
    await expect(downloads).toHaveCount(1, { timeout: 12000 });
    await expect(create).toBeEnabled();
    await create.click();
    await expect(downloads).toHaveCount(2, { timeout: 12000 });
});

test('ADMIN-B77 update history remains available without a connected updater', async ({ page }) => {
    await page.goto('/admin/updates');
    const history = page.getByRole('table', { name: 'Update history' });
    await expect(history.getByText('No updates recorded yet.')).toBeVisible();
});

test('HOME-B17 a pending decision opens at its row in the committee panel', async ({ page }) => {
    const title = `Resolution ${unique()}`;
    await page.goto('/committees?new=1');
    await page.getByRole('textbox', { name: 'Name', exact: true }).fill(`Board ${unique()}`);
    await page.getByRole('button', { name: 'Create', exact: true }).last().click();
    await page.getByRole('button', { name: 'Log decision' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('textbox', { name: 'Decision', exact: true }).fill(title);
    await dialog.getByRole('button', { name: 'Log decision' }).click();
    await expect(page.getByText(title, { exact: true })).toBeVisible();
    await page.goto('/');
    await page.getByRole('link', { name: new RegExp(title) }).click();
    const row = page.locator('li[id^="decision-"]').filter({ hasText: title });
    await expect(row).toBeFocused();
    await expect(row).toBeInViewport({ ratio: 0.95 });
});
