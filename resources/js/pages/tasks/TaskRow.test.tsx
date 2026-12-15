import { cleanup, fireEvent, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages as renderBare } from '@/testing/render';

import { TaskDetail } from './TaskDetail';
import { TaskRow } from './TaskRow';
import { TaskSnoozeButton } from './TaskSnooze';
import type { Task, TaskRecord } from './types';

const today = '2026-12-03';

const task: Task = {
    id: 'a',
    revision: 1,
    title: 'Send the board pack',
    description: null,
    status: 'inbox',
    priority: null,
    due_date: null,
    band: 'nodate',
    owner: null,
};

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));
// The record's completion toggle posts through the adapter and reports through the toast host.
vi.mock('@/entity/adapter/useAction', () => ({ SaveError: Error, useAction: () => async () => {} }));

const renderWithMessages = (ui: ReactElement) =>
    renderBare(
        <ToastHost label="Notifications" closeLabel="Close">
            {ui}
        </ToastHost>,
    );

afterEach(cleanup);

describe('TaskRow', () => {
    it('TASKS-B04: keeps the source note with the title and the deadline with the task state', () => {
        const source_note = { id: 'n1', title: 'Board meeting', deleted: false };
        renderWithMessages(
            <TaskRow
                task={{ ...task, source_note, priority: 'urgent', due_date: today, band: 'today' }}
                today={today}
            />,
        );
        expect(screen.getByText(source_note.title).closest('[data-card-facts]')).toBeTruthy();
        expect(screen.getByText('Today').closest('time')?.parentElement?.contains(screen.getByText('Urgent'))).toBe(
            true,
        );
    });

    it('TASKS-B04: collapses a multiline description into a single excerpt', () => {
        renderWithMessages(
            <TaskRow task={{ ...task, description: '  Check the\n  final figures.  ' }} today={today} />,
        );
        expect(screen.getByText('Check the final figures.', { normalizer: (text) => text })).toBeTruthy();
    });

    it('TASKS-B03: says how late a task is, in the same words as the record', () => {
        renderWithMessages(<TaskRow task={{ ...task, due_date: '2026-12-02', band: 'overdue' }} today={today} />);

        expect(screen.getByText('Yesterday').closest('time')?.getAttribute('title')).toBe('Dec 2, 2026');
    });

    it('names today, tomorrow and the weekday for the week ahead', () => {
        renderWithMessages(
            <>
                <TaskRow task={{ ...task, due_date: today, band: 'today' }} today={today} />
                <TaskRow task={{ ...task, due_date: '2026-12-04', band: 'week' }} today={today} />
                <TaskRow task={{ ...task, due_date: '2026-12-06', band: 'week' }} today={today} />
                <TaskRow task={{ ...task, due_date: '2026-12-20', band: 'later' }} today={today} />
            </>,
        );

        expect(screen.getByText('Today')).toBeTruthy();
        expect(screen.getByText('Tomorrow')).toBeTruthy();
        expect(screen.getByText('Sunday')).toBeTruthy();
        expect(screen.getByText('Dec 20, 2026')).toBeTruthy();
    });

    it('marks only urgent and high priority, and leaves next action unlabelled', () => {
        renderWithMessages(
            <>
                <TaskRow task={{ ...task, priority: 'urgent', status: 'next_action' }} today={today} />
                <TaskRow task={{ ...task, priority: 'medium', status: 'waiting_on' }} today={today} />
            </>,
        );

        expect(screen.getByText('Urgent')).toBeTruthy();
        expect(screen.queryByText('Medium')).toBeNull();
        expect(screen.queryByText('Next action')).toBeNull();
        expect(screen.getByText('Waiting on')).toBeTruthy();
    });

    it('TASKS-B23: shows the wake-up date on a snoozed task row', () => {
        renderWithMessages(<TaskRow task={{ ...task, snoozed_until: '2027-01-02' }} today={today} />);

        expect(screen.getByText('Until Jan 2, 2027')).toBeTruthy();
    });

    it('TASKS-B03: shows Today in danger tone when a task due today is past the 6 PM cutoff', () => {
        renderWithMessages(<TaskRow task={{ ...task, due_date: today, band: 'overdue' }} today={today} />);

        expect(screen.getByText('Today').closest('time')?.className).toContain('text-danger');
    });
});

describe('TaskRow progress', () => {
    it('TASKS-B04: checklist progress, state and priority share a line above the deadline', () => {
        renderWithMessages(
            <TaskRow
                task={{
                    ...task,
                    subtasks: { done: 1, total: 4 },
                    priority: 'urgent',
                    status: 'waiting_on',
                    due_date: today,
                    band: 'today',
                }}
                today={today}
            />,
        );
        const pill = screen.getByRole('progressbar').parentElement;
        const line = pill?.parentElement;
        expect(line?.lastElementChild).toBe(pill);
        expect(line?.contains(screen.getByText('Waiting on'))).toBe(true);
        expect(line?.contains(screen.getByText('Urgent'))).toBe(true);
        expect(line?.contains(screen.getByText('Today'))).toBe(false);
    });

    it('TASKS-B08: a task with a checklist says how far it is', () => {
        renderWithMessages(<TaskRow task={{ ...task, subtasks: { done: 1, total: 3 } }} today={today} />);

        expect(screen.getByText('1/3')).toBeTruthy();
        expect(screen.getByText('1 / 3 subtasks')).toBeTruthy();
    });

    it('TASKS-B08: a row a save filled with the checklist says nothing until it reloads', () => {
        const saved = { ...task, subtasks: [] } as unknown as Task;
        renderWithMessages(<TaskRow task={saved} today={today} />);

        expect(screen.queryByRole('progressbar')).toBeNull();
    });
});

describe('TaskDetail', () => {
    const record: TaskRecord = {
        ...task,
        description: 'Slides and the minutes.',
        priority: 'high',
        due_date: today,
        band: 'today',
        created_at: '2026-12-01T08:00:00Z',
        updated_at: '2026-12-02T09:30:00Z',
        activity: [],
        comments: [],
        can_comment: true,
        max_pinned_comments: 1,
        deleted_at: null,
        deleted_op_id: null,
        subtasks: [],
        deleted_subtasks: [],
    };

    it('TASKS-B04: the open record groups all six properties including the description', () => {
        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={record}
                today={today}
                api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        expect(screen.getByRole('heading', { level: 2 })).toBeTruthy();
        expect(screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Task title' }).value).toBe(
            'Send the board pack',
        );
        expect(screen.queryByText('Details')).toBeNull();
        expect(screen.getByRole('combobox', { name: 'Assignee' })).toBeTruthy();
        expect(screen.getByRole('combobox', { name: 'Status' })).toBeTruthy();
        expect(screen.getByRole('combobox', { name: 'Priority' })).toBeTruthy();
        expect(screen.getByRole('combobox', { name: 'Committee' })).toBeTruthy();
        expect(screen.getByText('Inbox')).toBeTruthy();
        expect(screen.getByText('High')).toBeTruthy();
        // EP-B25: the accent on a date due today is said in a word as well.
        expect(screen.getByRole('button', { name: 'Due date' }).textContent).toMatch(/2026.*Today/);
        const description = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Description' });
        expect(description.value).toBe('Slides and the minutes.');
        const sheet = description.closest('.property-sheet');
        expect(sheet?.querySelectorAll('.property')).toHaveLength(6);
        expect(sheet?.lastElementChild?.contains(description)).toBe(true);
    });

    it('EP-B25: leaving the title saves a trimmed, changed name and nothing else', () => {
        const save = vi.fn<(patch: object) => void>();

        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={record}
                today={today}
                api={{ save, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        const title = screen.getByRole('textbox', { name: 'Task title' });

        fireEvent.blur(title);
        expect(save).not.toHaveBeenCalled();

        fireEvent.change(title, { target: { value: '  Send the pack  ' } });
        fireEvent.blur(title);

        expect(save).toHaveBeenCalledExactlyOnceWith({ title: 'Send the pack' });
    });

    it('EP-B11: an empty title says why and is not saved', () => {
        const save = vi.fn<(patch: object) => void>();

        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={record}
                today={today}
                api={{ save, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        const title = screen.getByRole('textbox', { name: 'Task title' });

        fireEvent.change(title, { target: { value: ' ' } });
        fireEvent.blur(title);

        expect(save).not.toHaveBeenCalled();
        expect(title.getAttribute('aria-invalid')).toBe('true');
        expect(screen.getByRole('alert').textContent).toBe('Enter a title before leaving this field.');
    });

    it('a task in the trash is read, not edited', () => {
        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={{ ...record, deleted_at: '2026-12-02T10:00:00Z', deleted_op_id: 'op' }}
                today={today}
                api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        expect(screen.getByRole('heading', { level: 2, name: 'Send the board pack' })).toBeTruthy();
        expect(screen.queryByRole('textbox', { name: 'Task title' })).toBeNull();
        expect(screen.getByRole<HTMLFieldSetElement>('group', { name: 'Details' }).disabled).toBe(true);
    });

    it('ACCESS-I07: an assigned task with can_edit=false renders read-only fields and a plain heading', () => {
        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={{ ...record, can_edit: false, can_delete: false }}
                today={today}
                api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        expect(screen.getByRole('heading', { level: 2, name: 'Send the board pack' })).toBeTruthy();
        expect(screen.queryByRole('textbox', { name: 'Task title' })).toBeNull();
        expect(screen.getByRole<HTMLFieldSetElement>('group', { name: 'Details' }).disabled).toBe(true);
    });

    it('ACCESS-I04 ACCESS-I07: a subtask_only parent renders only its title and subtasks', () => {
        renderWithMessages(
            <TaskDetail
                people={[]}
                committees={[]}
                task={{
                    ...record,
                    subtask_only: true,
                    can_edit: false,
                    can_delete: false,
                    can_comment: false,
                    description: null,
                    priority: null,
                    due_date: null,
                    subtasks: [
                        {
                            ...task,
                            id: 'sub-1',
                            title: 'Prepare slide 3',
                            deleted_op_id: null,
                            can_edit: false,
                            can_delete: false,
                        },
                    ],
                }}
                today={today}
                api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
            />,
        );

        expect(screen.getByRole('heading', { level: 2, name: 'Send the board pack' })).toBeTruthy();
        expect(screen.getByText('Prepare slide 3')).toBeTruthy();
        expect(screen.queryByRole('group')).toBeNull();
        expect(screen.queryByRole('textbox', { name: 'Description' })).toBeNull();
    });

    it('TASKS-B23: offers Snooze in the panel bar and Wake now only while snoozed', () => {
        const api = {
            save: () => {},
            errors: {},
            close: () => {},
            settled: (run: () => void) => run(),
            revision: () => 1,
        };
        renderWithMessages(
            <>
                <TaskSnoozeButton task={record} today={today} api={api} />
                <TaskDetail people={[]} committees={[]} task={record} today={today} api={api} />
            </>,
        );

        expect(screen.getByRole('button', { name: 'Snooze' })).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Wake now' })).toBeNull();

        cleanup();
        const snoozed = { ...record, snoozed_until: '2027-01-02' };
        renderWithMessages(
            <>
                <TaskSnoozeButton task={snoozed} today={today} api={api} />
                <TaskDetail people={[]} committees={[]} task={snoozed} today={today} api={api} />
            </>,
        );

        expect(screen.getByRole('button', { name: 'Change snooze' })).toBeTruthy();
        expect(screen.getByRole('button', { name: 'Wake now' })).toBeTruthy();
    });

    it('TASKS-B24: renders a closed task read-only without the completion toggle', () => {
        const api = {
            save: () => {},
            errors: {},
            close: () => {},
            settled: (run: () => void) => run(),
            revision: () => 1,
        };
        renderWithMessages(
            <TaskDetail people={[]} committees={[]} task={{ ...record, status: 'closed' }} today={today} api={api} />,
        );

        expect(screen.getByText('Reopen from the menu to edit this closed task.')).toBeTruthy();
        expect(screen.queryByRole('checkbox')).toBeNull();
        expect(screen.getByRole<HTMLFieldSetElement>('group', { name: 'Details' }).disabled).toBe(true);
    });
});
