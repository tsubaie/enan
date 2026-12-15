import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { ChannelTable, kinds, type Channels } from './Notifications';

vi.mock('@inertiajs/react', () => ({ Head: () => null, Link: () => null }));

afterEach(cleanup);

const channels = Object.fromEntries(
    Object.keys(kinds).map((kind) => [kind, { in_app: true, email: false }]),
) as Channels;

test('NOTIF-B31: each kind has a switch for the app and one for email', () => {
    renderWithMessages(<ChannelTable channels={channels} disabled={false} onChange={() => {}} />);

    expect(screen.getAllByRole('checkbox')).toHaveLength(Object.keys(kinds).length * 2);
    expect(
        screen.getByRole('checkbox', { name: 'A task is assigned to them: Email' }).getAttribute('aria-checked'),
    ).toBe('false');
});

test('NOTIF-B31: a switch saves every kind, with the one it changed', () => {
    const onChange = vi.fn();
    renderWithMessages(<ChannelTable channels={channels} disabled={false} onChange={onChange} />);

    fireEvent.click(screen.getByRole('checkbox', { name: 'A task is assigned to them: Email' }));

    expect(onChange).toHaveBeenCalledWith({ ...channels, 'task.assigned': { in_app: true, email: true } });
});
