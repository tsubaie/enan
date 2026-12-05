import { cleanup, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { Connection } from './Ai';

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Form: () => null,
    router: { visit: () => {} },
}));

afterEach(cleanup);

const failed = (error: string) =>
    ({ source: 'saved', connection: { state: 'failed', checked_at: null, error } }) as const;

// The words are the server's (`actions::ai::test`, proved in tests/admin_ai.rs).
test('ADMIN-B23: a failed connection test names its cause', () => {
    renderWithMessages(<Connection ai={failed('invalid_key')} />);
    expect(screen.getByText('The key was not accepted. Check it and save it again.')).toBeTruthy();
    cleanup();

    renderWithMessages(<Connection ai={failed('billing')} />);
    expect(screen.getByText('The OpenRouter account has run out of credit.')).toBeTruthy();
});
