import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreatePerson } from './CreatePerson';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

const mount = () => renderWithMessages(<CreatePerson api={{ action: '/people', cancel: () => {} }} />);

const fill = (name: string) => fireEvent.change(screen.getByLabelText('Full name'), { target: { value: name } });

describe('CreatePerson', () => {
    it('PEOPLE-B01: a person needs only a name, and is external and not assignable until said otherwise', () => {
        mount();
        fill('Amal Hassan');
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/people', {
            full_name: 'Amal Hassan',
            kind: 'external',
            notes: '',
        });
    });

    it('PEOPLE-B01: a note written in the form is sent with the name', () => {
        mount();
        fill('Amal Hassan');
        fireEvent.change(screen.getByRole('textbox', { name: 'Notes' }), { target: { value: 'Met at the forum' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenLastCalledWith('/people', {
            full_name: 'Amal Hassan',
            kind: 'external',
            notes: 'Met at the forum',
        });
    });

    it('PEOPLE-B11: choosing internal ticks the assignment box, which can be cleared', () => {
        mount();
        fill('Amal Hassan');
        fireEvent.click(screen.getByRole('radio', { name: 'Internal' }));
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenLastCalledWith('/people', {
            full_name: 'Amal Hassan',
            kind: 'internal',
            is_assignable: 'true',
            notes: '',
        });

        fireEvent.click(screen.getByRole('checkbox'));
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenLastCalledWith('/people', { full_name: 'Amal Hassan', kind: 'internal', notes: '' });
    });

    it('PEOPLE-I01: a name already in the directory is said under the field, and is created only when asked again', () => {
        server.errors = { full_name: 'duplicate' };
        mount();
        fill('Amal Hassan');
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(screen.getByRole('alert').textContent).toBe('A person with this name is already in the directory.');

        fireEvent.click(screen.getByRole('button', { name: 'Create another person' }));

        expect(posted).toHaveBeenLastCalledWith('/people', {
            full_name: 'Amal Hassan',
            kind: 'external',
            confirm_duplicate: 'true',
            notes: '',
        });
    });

    it('PEOPLE-I01: a confirmation does not carry over to a different name', () => {
        server.errors = { full_name: 'duplicate' };
        mount();
        fill('Amal Hassan');
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));
        fireEvent.click(screen.getByRole('button', { name: 'Create another person' }));
        fill('Badr Saleh');
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenLastCalledWith('/people', { full_name: 'Badr Saleh', kind: 'external', notes: '' });
    });
});
