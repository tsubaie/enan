import { expect, test, unique } from './test';

test('TASKS-B01 TASKS-B02a TASKS-B04 a task is created, renamed in its record, and completed', async ({ page }) => {
    const title = `Book the venue ${unique()}`;

    await page.goto('/tasks?new=1');
    await page.getByRole('textbox', { name: 'Task title', exact: true }).fill(title);
    await page.getByRole('button', { name: 'Create', exact: true }).last().click();
    await page.waitForURL(/panel=/);

    const record = page.getByRole('complementary').last();
    const name = record.getByRole('textbox', { name: 'Task title', exact: true });
    await expect(name).toHaveValue(title);
    await name.fill(`${title} for June`);
    const saved = page.waitForResponse((response) => response.request().method() === 'PATCH');
    await name.press('Enter');
    await saved;
    await page.reload();
    await expect(name).toHaveValue(`${title} for June`);

    await record.getByRole('button', { name: 'Mark complete', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Undo' })).toBeVisible();
    await page.goto('/tasks?view=completed&layout=table');
    await expect(page.locator('.entity-card').filter({ hasText: title })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Table', exact: true })).toHaveCount(0);
    await expect(page.getByRole('checkbox', { name: `Reopen ${title} for June` })).toBeChecked();
});

test('PEOPLE-B01 NOTES-B08 a person is added and a note that mentions them lists them', async ({ page }) => {
    const person = `Noura ${unique()}`;

    await page.goto('/people?new=1');
    await page.getByRole('textbox', { name: 'Full name', exact: true }).fill(person);
    await page.getByRole('button', { name: 'Create', exact: true }).last().click();
    await page.waitForURL(/panel=/);
    await expect(page.getByRole('heading', { name: person, level: 2 })).toBeVisible();

    await page.goto('/notes?new=1');
    await page.getByRole('textbox', { name: 'Note title', exact: true }).fill(`Budget review ${unique()}`);
    await page.getByRole('button', { name: 'Create', exact: true }).last().click();
    await page.waitForURL(/panel=/);

    const content = page.getByRole('textbox', { name: 'Content', exact: true });
    await content.click();
    await content.pressSequentially(`Agreed with @${person.slice(0, 5)}`);
    await page.getByRole('listbox', { name: 'Mention someone' }).getByRole('option', { name: person }).click();
    await content.pressSequentially(' on the budget.');
    const saved = page.waitForResponse((response) => response.request().method() === 'PATCH');
    await content.blur();
    await saved;

    await page.reload();
    const record = page.getByRole('complementary').last();
    await expect(record.locator('mark', { hasText: person })).toBeVisible();
    await expect(record.getByRole('link', { name: person })).toBeVisible();
});

test('SEARCH-B10 U08 recent records resolve from identities after reload', async ({ page }) => {
    const title = `Venue inspection ${unique()}`;
    await page.goto('/tasks?new=1');
    await page.getByRole('textbox', { name: 'Task title', exact: true }).fill(title);
    await page.getByRole('button', { name: 'Create', exact: true }).last().click();
    await page.waitForURL(/panel=/);
    await page.goto('/');
    await page.keyboard.press('Control+k');
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('searchbox').fill(title);
    await dialog.getByRole('button', { name: 'Open ' + title, exact: true }).click();
    await page.waitForURL(/panel=/);
    const history = await page.evaluate(
        () => Object.entries(localStorage).find(([key]) => key.startsWith('enan.search.recent.'))?.[1],
    );
    expect(history).toBeTruthy();
    expect(history).not.toContain(title);
    await page.goto('/');
    const loaded = page.waitForResponse((response) => response.url().includes('/search/recent?'));
    await page.keyboard.press('Control+k');
    expect((await loaded).status()).toBe(200);
    await expect(dialog.getByRole('button', { name: 'Open ' + title, exact: true })).toBeVisible();
});
