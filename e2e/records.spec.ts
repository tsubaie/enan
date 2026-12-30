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

test.describe('with AI shown', () => {
    // The page is told AI is on after the server has left the recorder's words out.
    test.use({ expectedError: /MISSING_MESSAGE: voice/u });

    test('NOTES-B28 a phone leaves the expanded note, and its row fits, in both languages @phone', async ({ page }) => {
        // The insets of a phone with a notch, which the browser under test has none of.
        const devtools = await page.context().newCDPSession(page);
        await devtools.send('Emulation.setSafeAreaInsetsOverride', { insets: { top: 62, bottom: 34 } });
        // AI needs a provider to be switched on, and its button is what makes the row a tight fit.
        await page.route(/\/notes\?/, async (route) => {
            const response = await route.fetch();
            await route.fulfill({
                response,
                body: (await response.text()).replace('"ai_enabled":false', '"ai_enabled":true'),
            });
        });
        await page.route('**/ai/proposals', (route) => route.fulfill({ json: null }));

        await page.goto('/notes?new=1');
        await page.getByRole('textbox', { name: 'Note title', exact: true }).fill(`Board prep ${unique()} `.repeat(4));
        await page.getByRole('button', { name: 'Create', exact: true }).last().click();
        await page.waitForURL(/panel=/);
        const content = page.getByRole('textbox', { name: 'Content', exact: true });
        await content.fill('Agenda');
        const saved = page.waitForResponse((response) => response.request().method() === 'PATCH');
        await content.blur();
        await saved;

        // English last: the language is the account's, and the other journeys read it.
        const languages = [
            {
                language: 'العربية',
                exit: 'إنهاء العرض الموسّع',
                improve: 'تحسين بالذكاء الاصطناعي',
                write: 'كتابة',
                text: 'المحتوى',
            },
            {
                language: 'English',
                exit: 'Exit expanded view',
                improve: 'Improve with AI',
                write: 'Write',
                text: 'Content',
            },
        ];
        const note = new URL(page.url());
        note.searchParams.set('focus', 'content');

        for (const { language, exit, improve, write, text } of languages) {
            await page.goto('/account');
            await page.getByRole('button', { name: /More|المزيد/ }).click();
            await page.getByRole('dialog').getByRole('radio', { name: language }).click();
            const rtl = language !== 'English';
            await expect(page.locator('html')).toHaveAttribute('dir', rtl ? 'rtl' : 'ltr');

            await page.goto(`${note.pathname}${note.search}`);
            const sheet = page.getByRole('dialog');
            const back = sheet.getByRole('button', { name: exit });

            for (const width of [320, 375, 390, 430]) {
                await page.setViewportSize({ width, height: 812 });

                for (const writing of [false, true]) {
                    if (writing) {
                        await sheet.getByRole('radio', { name: write }).check({ force: true });
                        await expect(sheet.getByRole('textbox', { name: text })).toBeFocused();
                    }

                    // One way out: the lights are a desktop's.
                    await expect(back).toHaveCount(1);
                    const exitBox = (await back.boundingBox())!;
                    expect(exitBox.y).toBeGreaterThanOrEqual(62);
                    expect(Math.min(exitBox.width, exitBox.height)).toBeGreaterThanOrEqual(44);
                    expect(rtl ? width - exitBox.x - exitBox.width : exitBox.x).toBeLessThan(16);

                    const toolbar = sheet.getByRole('toolbar');
                    await expect(toolbar.getByRole('button', { name: improve })).toBeVisible();
                    const controls = await toolbar.locator('button, label').evaluateAll((elements) =>
                        elements.map((element) => {
                            const { left, right, height } = element.getBoundingClientRect();

                            return { left, right, height, button: element.tagName === 'BUTTON' };
                        }),
                    );
                    for (const { left, right, height, button } of controls) {
                        expect(left).toBeGreaterThanOrEqual(0);
                        expect(right).toBeLessThanOrEqual(width);
                        if (button) expect(height).toBeGreaterThanOrEqual(44);
                    }
                }
                await sheet.getByRole('textbox', { name: text }).press('Escape');
            }

            // Leaving while writing keeps what was written.
            await sheet.getByRole('radio', { name: write }).check({ force: true });
            await sheet.getByRole('textbox', { name: text }).fill(`Agenda ${language}`);
            const kept = page.waitForResponse((response) => response.request().method() === 'PATCH');
            await back.tap();
            await kept;
            await expect(sheet).toHaveCount(0);
            await expect(page.locator('.note-window')).toContainText(`Agenda ${language}`);
        }
    });
});
