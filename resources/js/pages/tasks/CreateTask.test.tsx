import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreateTask } from './CreateTask';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

const mount = () =>
    renderWithMessages(
        <CreateTask people={[]} committees={[]} today="2026-12-05" api={{ action: '/tasks', cancel: () => {} }} />,
    );

describe('CreateTask', () => {
    it('TASKS-B01: a task needs only a title, and goes to the inbox with nothing else set', () => {
        mount();

        fireEvent.change(screen.getByLabelText('Task title'), { target: { value: 'Call the bank' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/tasks', {
            title: 'Call the bank',
            description: '',
            status: 'inbox',
            priority: '',
            owner_id: '',
            due_date: '',
            committee_id: '',
        });
    });

    it('TASKS-B01: a title the server refuses is said under its field', () => {
        server.errors = { title: 'required' };
        mount();

        fireEvent.change(screen.getByLabelText('Task title'), { target: { value: ' ' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(screen.getByRole('alert').textContent).toBe('Check the entered values.');
    });

    it('EP-B21: the form is laid out as the record it will make: its title, its facts strip, its description', () => {
        mount();

        expect(screen.getByRole('heading', { name: 'New task' })).toBeTruthy();
        expect(document.querySelectorAll('.property-sheet .property')).toHaveLength(5);
        expect(document.querySelector('.property-strip')).not.toBeNull();
        expect(screen.getByRole('textbox', { name: 'Description' })).toBeTruthy();
        expect(screen.getByRole('button', { name: 'Cancel' })).toBeTruthy();
    });
});
