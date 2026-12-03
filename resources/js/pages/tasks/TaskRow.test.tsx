import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { addDays } from './due-label';
import { TaskDetail } from './TaskDetail';
import { TaskRow } from './TaskRow';
import type { Task, TaskRecord } from './types';

const today = '2026-12-03';

const task: Task = {
    id: 'a',
    title: 'Send the board pack',
    description: null,
    status: 'inbox',
    priority: null,
    due_date: null,
    band: 'nodate',
};

afterEach(cleanup);

describe('due dates', () => {
    it('adds days across a month end', () => {
        expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
        expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
    });
});

describe('TaskRow', () => {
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
});

describe('TaskDetail', () => {
    it('renders the record from the props the server test asserts', () => {
        const record: TaskRecord = {
            ...task,
            description: 'Slides and the minutes.',
            priority: 'high',
            due_date: today,
            band: 'today',
            revision: 1,
            created_at: '2026-12-01T08:00:00Z',
            updated_at: '2026-12-02T09:30:00Z',
            deleted_at: null,
        };

        renderWithMessages(<TaskDetail task={record} today={today} />);

        expect(screen.getByRole('heading', { level: 2, name: 'Send the board pack' })).toBeTruthy();
        expect(screen.getByText('Inbox')).toBeTruthy();
        expect(screen.getByText('High')).toBeTruthy();
        expect(screen.getByText('Today')).toBeTruthy();
        expect(screen.getByText('Slides and the minutes.')).toBeTruthy();
    });
});
