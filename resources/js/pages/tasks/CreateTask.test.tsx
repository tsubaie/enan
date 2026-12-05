import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import type { CreateApi } from '@/entity/core/types';
import { renderWithMessages } from '@/testing/render';

import { CreateTask } from './CreateTask';
import type { NewTask } from './types';

afterEach(cleanup);

function mount(api: Partial<CreateApi<NewTask>> = {}) {
    const submit = vi.fn<(fields: NewTask) => void>();

    renderWithMessages(
        <CreateTask
            today="2026-12-05"
            api={{ submit, cancel: () => {}, pending: false, errors: {}, detail: {}, ...api }}
        />,
    );

    return submit;
}

describe('CreateTask', () => {
    it('TASKS-B01: a task needs only a title, and goes to the inbox with nothing else set', () => {
        const submit = mount();

        fireEvent.change(screen.getByLabelText('Task title'), { target: { value: '  Call the bank  ' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(submit).toHaveBeenCalledWith({
            title: 'Call the bank',
            description: null,
            status: 'inbox',
            priority: null,
            due_date: null,
        });
    });

    it('EP-B21: the form shows the record’s properties on one sheet, and is not a record panel', () => {
        mount();

        expect(screen.getByRole('heading', { name: 'New task' })).toBeTruthy();
        expect(document.querySelectorAll('.property-sheet .property')).toHaveLength(3);
        expect(document.querySelector('.property-quiet')).toBeNull();
        expect(screen.getByRole('button', { name: 'Cancel' })).toBeTruthy();
    });
});
