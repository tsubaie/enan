import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreateCommittee } from './CreateCommittee';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

const mount = () => renderWithMessages(<CreateCommittee api={{ action: '/committees', cancel: () => {} }} />);

describe('CreateCommittee', () => {
    it('COMM-B01: a committee needs only a name, and starts internal and active', () => {
        mount();
        fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Audit Committee' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/committees', {
            name: 'Audit Committee',
            scope: 'internal',
            status: 'active',
            ownership: '',
            description: '',
        });
    });

    it('COMM-A04: a name another committee has is said under the name', () => {
        server.errors = { name: 'duplicate' };
        mount();
        fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Audit Committee' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(screen.getByRole('alert').textContent).toBe('A committee with this name already exists.');
    });
});
