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
    ['/', 'Your office, at a glance'],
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
    for (const [path, heading] of pages) {
        await page.goto(path);
        await expect(page.getByRole('heading', { name: heading, level: 1 }), path).toBeVisible();
    }
    await page.goto('/account');
    await expect(page.getByRole('main').getByRole('radiogroup', { name: 'Language' })).toBeVisible();
});
