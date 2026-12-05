import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityActivity } from './EntityActivity';

afterEach(cleanup);

it('EP-B49: the timeline is closed until its heading is pressed, then lists what was done, by whom, ending at Created', () => {
    renderWithMessages(
        <EntityActivity
            createdAt="2026-12-01T07:00:00Z"
            entries={[
                { action: 'task.completed', actor: 'Noura', at: '2026-12-02T09:30:00Z' },
                { action: 'task.updated', actor: null, at: '2026-12-01T08:00:00Z' },
            ]}
        />,
    );

    const heading = screen.getByRole('button', { name: 'Activity' });

    expect(heading.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryAllByRole('listitem')).toHaveLength(0);

    fireEvent.click(heading);

    const lines = screen.getAllByRole('listitem').map((line) => line.textContent);

    expect(heading.getAttribute('aria-expanded')).toBe('true');
    expect(lines).toHaveLength(3);
    expect(lines[0]).toMatch(/^CompletedNoura/);
    expect(lines[1]).toMatch(/^Edited/);
    expect(lines[2]).toMatch(/^Created/);
});

it('EP-B49: a record with no history and no created date has no activity section', () => {
    const { container } = renderWithMessages(<EntityActivity entries={[]} />);

    expect(container.textContent).toBe('');
});
