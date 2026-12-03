import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityList } from './EntityList';

const items = [
    { id: 'a', title: 'First' },
    { id: 'b', title: 'Second' },
];

afterEach(cleanup);

describe('EntityList', () => {
    it('EP-B20: a row is one button that opens its record', () => {
        const open = vi.fn<(id: string) => void>();

        renderWithMessages(
            <EntityList items={items} current={null} row={(item) => item.title} open={open} create={() => {}} />,
        );

        expect(screen.getAllByRole('button')).toHaveLength(2);

        fireEvent.click(screen.getByRole('button', { name: 'Second' }));

        expect(open).toHaveBeenCalledWith('b');
    });

    it('EP-B20: a leading control sits outside the button that opens the row', () => {
        renderWithMessages(
            <EntityList
                items={items}
                current={null}
                row={(item) => item.title}
                lead={(item) => <input type="checkbox" aria-label={`Complete ${item.title}`} />}
                open={() => {}}
                create={() => {}}
            />,
        );

        const opener = screen.getByRole('button', { name: 'First' });

        expect(opener.contains(screen.getByRole('checkbox', { name: 'Complete First' }))).toBe(false);
    });

    it('marks the open record as the current row', () => {
        renderWithMessages(
            <EntityList items={items} current="b" row={(item) => item.title} open={() => {}} create={() => {}} />,
        );

        expect(screen.getByRole('button', { name: 'Second' }).getAttribute('aria-current')).toBe('true');
        expect(screen.getByRole('button', { name: 'First' }).getAttribute('aria-current')).toBeNull();
    });

    it('EP-B15: an empty list offers the primary action', () => {
        const create = vi.fn<() => void>();

        renderWithMessages(<EntityList items={[]} current={null} row={() => null} open={() => {}} create={create} />);

        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(screen.getByText('Nothing here yet')).toBeTruthy();
        expect(create).toHaveBeenCalledOnce();
    });
});
