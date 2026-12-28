import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntitySearch, SEARCH_DELAY } from './EntitySearch';
import { EntityToolbar, narrowed, RailCreate } from './EntityToolbar';

afterEach(() => {
    cleanup();
    vi.useRealTimers();
});

describe('the list bar', () => {
    it('EP-B33: a sort is not a filter', () => {
        const all = { view: 'all', q: '', sort: '', facets: {} };

        expect(narrowed({ ...all, sort: 'title' })).toBe(false);
        expect(narrowed({ ...all, q: 'lease' })).toBe(true);
        expect(narrowed({ ...all, view: 'today' })).toBe(true);
    });

    it('TASKS-B05: a facet in use narrows the list and is counted on Filter; an empty one is neither', () => {
        const state = { view: 'all', q: '', sort: '', facets: { priority: 'urgent', due: '' } };
        const openFilters = vi.fn<() => void>();
        const bar = { createLabel: 'Add task', searchLabel: 'Search tasks', sorts: [], covered: false, facets: true };
        const noop = () => {};

        expect(narrowed(state)).toBe(true);
        expect(narrowed({ ...state, facets: { priority: '', due: '' } })).toBe(false);

        renderWithMessages(
            <EntityToolbar {...bar} state={state} change={noop} create={noop} openFilters={openFilters} />,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Filters · 1' }));

        expect(openFilters).toHaveBeenCalledOnce();
    });

    it('EP-B39: search, filter, sort and selection follow the same reading order', () => {
        const noop = () => {};
        renderWithMessages(
            <EntityToolbar
                state={{ view: 'all', q: '', sort: 'title', facets: {} }}
                searchLabel="Search notes"
                createLabel="Add note"
                sorts={[{ id: 'title', label: 'Title' }]}
                facets
                covered={false}
                selection={{ selecting: false, toggle: noop }}
                change={noop}
                create={noop}
                openFilters={noop}
            />,
        );
        const controls = [
            screen.getByRole('searchbox'),
            screen.getByRole('button', { name: 'Filter' }),
            screen.getByRole('combobox'),
            screen.getByRole('button', { name: /select/i }),
        ];
        for (const [index, control] of controls.slice(1).entries()) {
            expect(controls[index]!.compareDocumentPosition(control) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
        }
    });

    it('EP-B41: the rail and mobile create buttons name the record they add', () => {
        const create = vi.fn<() => void>();
        const noop = () => {};
        renderWithMessages(
            <>
                <RailCreate create={create} label="Add task" />
                <EntityToolbar
                    state={{ view: 'all', q: '', sort: '', facets: {} }}
                    createLabel="Add task"
                    searchLabel="Search tasks"
                    sorts={[]}
                    covered={false}
                    change={noop}
                    create={create}
                    openFilters={noop}
                />
            </>,
        );

        const buttons = screen.getAllByRole('button', { name: 'Add task' });
        expect(buttons).toHaveLength(2);
        for (const button of buttons) fireEvent.click(button);
        expect(create).toHaveBeenCalledTimes(2);
    });

    it('EP-B58: Clear stands in the search field only while there is something to clear, and keeps the view', () => {
        const change = vi.fn<() => void>();
        const noop = () => {};
        const show = (facets: Record<string, string>) => (
            <EntityToolbar
                createLabel="Add task"
                searchLabel="Search tasks"
                sorts={[]}
                covered={false}
                facets
                state={{ view: 'today', q: '', sort: '', facets }}
                change={change}
                create={noop}
                openFilters={noop}
            />
        );

        renderWithMessages(show({ priority: '' }));
        expect(screen.queryByRole('button', { name: 'Clear filters' })).toBeNull();
        fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'budget' } });
        fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
        expect(screen.getByRole<HTMLInputElement>('searchbox').value).toBe('');
        expect(document.activeElement).toBe(screen.getByRole('searchbox'));
        cleanup();

        renderWithMessages(show({ priority: 'urgent' }));
        fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
        expect(change).toHaveBeenLastCalledWith({ q: '', facets: { priority: '' } });
    });

    it('EP-B57: a list opened from a record offers the way back to it', () => {
        const go = vi.fn<() => void>();
        const noop = () => {};

        renderWithMessages(
            <EntityToolbar
                state={{ view: 'completed', q: '', sort: '', facets: {} }}
                createLabel="Add task"
                searchLabel="Search tasks"
                sorts={[]}
                covered={false}
                change={noop}
                create={noop}
                openFilters={noop}
                back={{ label: 'Audit Committee', go }}
            />,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Back to Audit Committee' }));

        expect(go).toHaveBeenCalledOnce();
    });

    it("EP-B41: the search field carries the module's name and searches after a pause", () => {
        vi.useFakeTimers();
        const search = vi.fn<(query: string) => void>();

        renderWithMessages(
            <EntitySearch query="" label="Search tasks" search={search} clear={() => {}} narrowed={false} />,
        );

        const field = screen.getByRole('searchbox', { name: 'Search tasks' });

        fireEvent.change(field, { target: { value: 'le' } });
        fireEvent.change(field, { target: { value: 'lease' } });
        act(() => void vi.advanceTimersByTime(SEARCH_DELAY - 1));

        expect(search).not.toHaveBeenCalled();

        act(() => void vi.advanceTimersByTime(1));

        expect(search).toHaveBeenCalledExactlyOnceWith('lease');
    });
});
