import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityActivity } from './EntityActivity';

afterEach(cleanup);

it('EP-B49: the timeline waits behind the History button, then lists what was done, by whom, ending at Created', async () => {
    renderWithMessages(
        <EntityActivity
            createdAt="2026-12-01T07:00:00Z"
            entries={[
                { action: 'subtask.completed', actor: 'Noura', at: '2026-12-02T09:30:00Z', about: 'Book the room' },
                { action: 'task.title_changed', actor: null, at: '2026-12-01T08:00:00Z' },
            ]}
        />,
    );

    expect(screen.queryAllByRole('listitem')).toHaveLength(0);

    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'History' }));
    });

    const lines = screen.getAllByRole('listitem').map((line) => line.textContent);

    expect(lines).toHaveLength(3);
    expect(lines[0]).toMatch(/^Subtask completedBook the roomNoura/);
    expect(lines[1]).toMatch(/^Title edited/);
    expect(lines[2]).toMatch(/^Created/);
});

it('EP-B49: a record with no history and no created date has no history button', () => {
    const { container } = renderWithMessages(<EntityActivity entries={[]} />);

    expect(container.textContent).toBe('');
});
