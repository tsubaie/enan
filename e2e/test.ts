import { expect, test as base } from '@playwright/test';

// Every journey also fails on an uncaught error in the page, which no assertion would notice.
export const test = base.extend<{ pageErrors: void }>({
    pageErrors: [
        async ({ page }, use) => {
            const errors: string[] = [];
            page.on('pageerror', (error) => errors.push(error.message));
            await use();
            expect(errors, 'uncaught errors in the page').toEqual([]);
        },
        { auto: true },
    ],
});

export { expect };

// A unique suffix, so records made by one run never meet those of an earlier one.
export const unique = () => Date.now().toString(36);
