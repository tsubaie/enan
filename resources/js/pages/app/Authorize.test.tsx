import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import Authorize from './Authorize';

vi.mock('@inertiajs/react', async () => ({ ...(await import('@/testing/inertia')), Head: () => null }));

beforeEach(() => posted.mockReset());
afterEach(cleanup);

const asked = {
    member: 'member-1',
    name: 'Nadia',
    email: 'nadia@example.com',
    code_challenge: 'challenge',
    state: 'state',
};

describe('app/Authorize', () => {
    it.each([
        ['Continue', 'continue'],
        ['Use another account', 'switch'],
        ['Cancel', 'cancel'],
    ])('MOBILE-B07: names the member, and %s answers for them', (name, decision) => {
        renderWithMessages(<Authorize asked={asked} />);

        expect(screen.getByText('Nadia')).toBeTruthy();
        expect(posted).not.toHaveBeenCalled();
        fireEvent.click(screen.getByRole('button', { name }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/app/authorize', {
            member: 'member-1',
            code_challenge: 'challenge',
            state: 'state',
            decision,
        });
    });

    it('MOBILE-B08: a request that cannot be answered says to start again', () => {
        renderWithMessages(<Authorize asked={null} />);

        expect(screen.getByText(/Start again from the app/)).toBeTruthy();
        expect(screen.queryByRole('button')).toBeNull();
    });
});
