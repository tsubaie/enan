import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityTable } from './EntityTable';
import type { Column } from './types';

type Item = { id: string; title: string; owner: string };

const items: Item[] = [
    { id: 'a', title: 'First', owner: 'Amal' },
    { id: 'b', title: 'Second', owner: 'Badr' },
];

const columns: Column<Item>[] = [
    { key: 'title', head: 'Title', primary: true, sort: 'title', cell: (item) => item.title },
    { key: 'owner', head: 'Owner', cell: (item) => item.owner },
];

const table = { title: 'Things', items, columns, current: null, sort: '', name: (item: Item) => item.title };

afterEach(cleanup);

describe('EntityTable', () => {
    it('EP-B29: a real table with one row header and one focusable control per record', () => {
        const open = vi.fn<(id: string) => void>();

        renderWithMessages(<EntityTable {...table} changeSort={() => {}} open={open} />);

        const row = screen.getByRole('row', { name: /Second/ });

        expect(screen.getByRole('table', { name: 'Things' })).toBeTruthy();
        expect(within(row).getByRole('rowheader').textContent).toBe('Second');
        expect(within(row).getAllByRole('button')).toHaveLength(1);

        fireEvent.click(within(row).getByRole('button'));
        expect(open).toHaveBeenCalledWith('b');
    });

    it('EP-B31: a sortable header orders by its column, and pressing it again returns to the default', () => {
        const changeSort = vi.fn<(sort: string) => void>();
        const first = renderWithMessages(<EntityTable {...table} changeSort={changeSort} open={() => {}} />);

        expect(within(screen.getByRole('columnheader', { name: 'Owner' })).queryByRole('button')).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: 'Title' }));
        expect(changeSort).toHaveBeenLastCalledWith('title');

        first.unmount();
        renderWithMessages(<EntityTable {...table} sort="title" changeSort={changeSort} open={() => {}} />);
        expect(screen.getByRole('columnheader', { name: 'Title' }).getAttribute('aria-sort')).toBe('other');

        fireEvent.click(screen.getByRole('button', { name: 'Title' }));
        expect(changeSort).toHaveBeenLastCalledWith('');
    });

    it('a selectable table gives each row a named checkbox beside its opening control', () => {
        const toggle = vi.fn<(id: string, on?: boolean) => void>();

        renderWithMessages(
            <EntityTable {...table} selection={{ selected: ['a'], toggle }} changeSort={() => {}} open={() => {}} />,
        );

        expect(screen.getByRole('checkbox', { name: 'Select First' }).getAttribute('aria-checked')).toBe('true');

        fireEvent.click(screen.getByRole('checkbox', { name: 'Select Second' }));
        expect(toggle).toHaveBeenCalledWith('b', true);
    });
});
