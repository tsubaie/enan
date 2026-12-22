import { expect, test as base } from '@playwright/test';

// Every journey also fails on an uncaught error in the page or an error in its console (a missing
// translation is one: use-intl reports MISSING_MESSAGE there), which no assertion would notice.
export const test = base.extend<{ expectedError: string | undefined; pageErrors: void }>({
    // Part of a console message a journey causes on purpose.
    expectedError: [undefined, { option: true }],
    pageErrors: [
        async ({ page, expectedError }, use) => {
            const errors: string[] = [];
            page.on('pageerror', (error) => errors.push(error.message));
            page.on('console', (message) => {
                const expected = expectedError !== undefined && message.text().includes(expectedError);
                if (message.type() === 'error' && !expected) {
                    errors.push(message.text());
                }
            });
            await use();
            expect(errors, 'errors in the page').toEqual([]);
        },
        { auto: true },
    ],
});

export { expect };

// A unique suffix, so records made by one run never meet those of an earlier one.
export const unique = () => Date.now().toString(36);
