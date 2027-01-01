import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
        overrides: [
            {
                files: ['resources/js/pages/**/*.tsx', 'resources/js/entity/adapter/**/*.tsx'],
                plugins: ['react', 'typescript', 'unicorn', 'oxc'],
                rules: {
                    'react/forbid-elements': [
                        'error',
                        {
                            forbid: [
                                { element: 'form', message: 'Use Inertia <Form> with named fields for submissions.' },
                            ],
                        },
                    ],
                },
            },
            // Leaf components render from their properties alone (ADR 0085): only pages, layouts, the
            // language hooks and entity/adapter may reach Inertia.
            {
                files: ['resources/js/components/**', 'resources/js/entity/core/**'],
                rules: {
                    'no-restricted-imports': [
                        'error',
                        {
                            patterns: [
                                {
                                    group: ['@inertiajs/*'],
                                    message: 'Leaf components take data and callbacks as properties (ADR 0085).',
                                },
                            ],
                        },
                    ],
                },
            },
        ],
    },
    test: {
        include: ['resources/js/**/*.test.{ts,tsx}'],
        environment: 'jsdom',
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        // `laravel api:document` writes docs/api.
        ignorePatterns: ['**/*.md', 'resources/views/**', 'docs/api/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            // The Rust server uses HTTP by default.
            detectTls: false,
        }),
        inertia(),
        react(),
        tailwindcss(),
    ]),
    server: {
        host: 'localhost',
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
