import { defineConfig, devices } from '@playwright/test';

// The browser journeys: a few paths through the app in a real browser, against a running install.
// `scripts/build/e2e-image.sh <image>` starts one on an empty database and runs them; CI does that
// with the image it has just built. Every journey runs in one database, so each makes its own records.
export default defineConfig({
    testDir: './e2e',
    forbidOnly: !!process.env.CI,
    // The journeys share the one administrator and database, so they run one at a time.
    workers: 1,
    retries: 0,
    reporter: process.env.CI ? [['list'], ['github']] : 'list',
    use: {
        baseURL: process.env.E2E_BASE_URL ?? 'http://localhost:8000',
        trace: 'retain-on-failure',
        screenshot: 'only-on-failure',
        reducedMotion: 'reduce',
    },
    projects: [
        { name: 'setup', testMatch: /sign-in\.setup\.ts/ },
        {
            name: 'desktop',
            use: { ...devices['Desktop Chrome'], storageState: 'e2e/.auth/admin.json' },
            dependencies: ['setup'],
            grepInvert: /@phone/,
        },
        {
            name: 'phone',
            use: { ...devices['Pixel 7'], storageState: 'e2e/.auth/admin.json' },
            dependencies: ['setup'],
            grep: /@phone/,
        },
    ],
});
