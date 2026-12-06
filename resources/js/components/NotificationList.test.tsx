import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { NotificationList, type Notice } from './NotificationList';

const assigned: Notice = {
    id: 'a',
    kind: 'task.assigned',
    title: 'Call the bank',
    actor: 'Noura',
    created_at: '2026-12-06T09:00:00Z',
    read: false,
};
const late: Notice = { ...assigned, id: 'b', kind: 'task.overdue', actor: null, read: true };

afterEach(cleanup);

describe('NotificationList', () => {
    it('NOTIF-B07: says what happened to which record, and marks the unread line', () => {
        renderWithMessages(<NotificationList notices={[assigned, late]} onOpen={() => {}} />);

        const rows = screen.getAllByRole('button');

        expect(rows[0].textContent).toContain('Noura assigned you Call the bank');
        expect(rows[0].textContent).toContain('New');
        expect(rows[1].textContent).toContain('Overdue: Call the bank');
        expect(rows[1].textContent).not.toContain('New');
    });

    it('NOTIF-B14: names nobody in particular when whoever caused it is gone', () => {
        renderWithMessages(<NotificationList notices={[{ ...assigned, actor: null }]} onOpen={() => {}} />);

        expect(screen.getByRole('button').textContent).toContain('Someone assigned you Call the bank');
    });

    it('NOTIF-B05: opening a line hands it to the caller', () => {
        const open = vi.fn();
        renderWithMessages(<NotificationList notices={[assigned]} onOpen={open} />);

        fireEvent.click(screen.getByRole('button'));

        expect(open).toHaveBeenCalledWith(assigned);
    });
});
