import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { Inbox } from 'lucide-react';
import { IntlProvider } from 'use-intl';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import en from '../../../lang/en.json';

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

    it('EP-B15: an empty list says what belongs in it and offers the primary action', () => {
        const create = vi.fn<() => void>();

        renderWithMessages(
            <EntityList
                items={[]}
                current={null}
                row={() => null}
                open={() => {}}
                create={create}
                empty={{ icon: Inbox, title: 'No tasks yet', description: 'Add your work.', action: 'New task' }}
            />,
        );

        fireEvent.click(screen.getByRole('button', { name: 'New task' }));

        expect(screen.getByRole('heading', { name: 'No tasks yet' })).toBeTruthy();
        expect(screen.getByText('Add your work.')).toBeTruthy();
        expect(create).toHaveBeenCalledOnce();
    });

    it('EP-B14: rows are listed under their group heading, with its count', () => {
        const rows = [
            { id: 'a', title: 'First', band: 'late' },
            { id: 'b', title: 'Second', band: 'late' },
            { id: 'c', title: 'Third', band: 'soon' },
        ];

        renderWithMessages(
            <EntityList
                items={rows}
                current={null}
                row={(item) => item.title}
                group={(item) => ({ key: item.band, heading: item.band === 'late' ? 'Overdue' : 'This week' })}
                partial={true}
                open={() => {}}
                create={() => {}}
            />,
        );

        const headings = screen.getAllByRole('heading', { level: 2 });

        // The last group may have more rows to come, so it does not claim a size.
        expect(headings.map((heading) => heading.textContent)).toEqual(['Overdue2', 'This week']);
    });

    it('EP-B15, EP-B41: a narrowed list with no rows offers Clear filters, not Create', () => {
        const clear = vi.fn<() => void>();

        renderWithMessages(
            <EntityList
                items={[]}
                current={null}
                row={() => null}
                narrowed={true}
                open={() => {}}
                create={() => {}}
                clear={clear}
            />,
        );

        expect(screen.getByText('No matching results')).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Create' })).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));

        expect(clear).toHaveBeenCalledOnce();
    });

    it('EP-B27: tiles sit in a grid under a heading that spans it, with a corner control outside the opener', () => {
        const { container } = renderWithMessages(
            <EntityList
                items={[...items, { id: 'c', title: 'Third' }]}
                current={null}
                tiles={true}
                row={(item) => item.title}
                group={(item) => ({ key: item.id === 'c' ? 'two' : 'one', heading: item.id === 'c' ? 'Two' : 'One' })}
                corner={(item) => <button type="button" aria-label={`Move ${item.title}`} />}
                open={() => {}}
                create={() => {}}
            />,
        );

        expect(container.querySelector('ul')?.className).toContain('entity-grid');
        expect(screen.getByRole('heading', { name: /One/ }).closest('li')?.className).toContain('col-span-full');
        expect(container.querySelectorAll('.entity-tile')).toHaveLength(3);
        // EP-B46: pressing a move button never opens the record.
        expect(
            screen.getByRole('button', { name: 'First' }).contains(screen.getByRole('button', { name: 'Move First' })),
        ).toBe(false);
        // A tile alone under its heading spans the row.
        expect(screen.getByRole('button', { name: 'Third' }).closest('li')?.getAttribute('data-group-tail')).toBe(
            'alone',
        );
    });

    it('EP-B12: the first rows cascade once, and a later render does not bring it back', () => {
        vi.useFakeTimers();
        const list = (rows: typeof items) => (
            <IntlProvider locale="en" messages={en} timeZone="UTC">
                <EntityList items={rows} current={null} row={(item) => item.title} open={() => {}} create={() => {}} />
            </IntlProvider>
        );
        const { container, rerender } = render(list(items));
        const ul = container.querySelector('ul');

        expect(ul?.hasAttribute('data-cascade')).toBe(true);

        vi.runAllTimers();
        expect(ul?.hasAttribute('data-cascade')).toBe(false);

        rerender(list([...items, { id: 'c', title: 'Third' }]));
        expect(ul?.hasAttribute('data-cascade')).toBe(false);
        vi.useRealTimers();
    });
});
