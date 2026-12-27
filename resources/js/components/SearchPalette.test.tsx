import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { searchLength, SearchPalette, type SearchHit } from './SearchPalette';

const taskHit: SearchHit = {
    module: 'tasks',
    id: '11111111-1111-1111-1111-111111111111',
    title: 'Budget review',
    subtitle: 'Finance Committee',
    href: '/tasks?panel=11111111-1111-1111-1111-111111111111',
    rank: 0,
};

const noteHit: SearchHit = {
    module: 'notes',
    id: '22222222-2222-2222-2222-222222222222',
    title: 'Q4 budget notes',
    subtitle: '2026-12-06',
    href: '/notes?panel=22222222-2222-2222-2222-222222222222',
    rank: 1,
};

afterEach(cleanup);

function resultButtons() {
    return screen.getAllByRole('button', { name: /^Open /u });
}

describe('SearchPalette', () => {
    it('SEARCH-B08: an empty search explains scope and keyboard actions and offers a close action', () => {
        const close = vi.fn();
        renderWithMessages(
            <SearchPalette
                open
                query=""
                pending={false}
                hits={[]}
                unavailable={[]}
                scope={null}
                onOpenChange={close}
                onQueryChange={() => {}}
                onOpenHit={() => {}}
                onScope={() => {}}
            />,
        );
        expect(screen.getByRole('searchbox').getAttribute('placeholder')).toContain('Search tasks');
        expect(screen.getByText('Type at least two characters to search.')).toBeTruthy();
        for (const label of ['Tasks', 'Notes', 'People', 'Committees', 'KPIs', 'Navigate']) {
            expect(screen.getByText(label)).toBeTruthy();
        }
        fireEvent.click(screen.getByRole('button', { name: 'Close' }));
        expect(close).toHaveBeenCalledWith(false);
    });

    it('SEARCH-B02: shows the minimum-length hint for queries under two characters', () => {
        renderWithMessages(
            <SearchPalette
                open={true}
                query="b"
                pending={false}
                hits={[]}
                unavailable={[]}
                scope={null}
                onOpenChange={() => {}}
                onQueryChange={() => {}}
                onOpenHit={() => {}}
                onScope={() => {}}
            />,
        );

        expect(screen.getByText('Type at least two characters to search.')).toBeTruthy();
    });

    it('SEARCH-B03, B04: preserves ranked order, formats date subtitles, and names unavailable modules', () => {
        renderWithMessages(
            <SearchPalette
                open={true}
                query="budget"
                pending={false}
                hits={[taskHit, noteHit, { ...taskHit, id: 'third', title: 'Third result' }]}
                unavailable={['kpis']}
                scope={null}
                onOpenChange={() => {}}
                onQueryChange={() => {}}
                onOpenHit={() => {}}
                onScope={() => {}}
            />,
        );

        expect(screen.getByRole('status').textContent).toContain('KPIs');
        expect(screen.getByRole('heading', { name: 'Best matches' })).toBeTruthy();
        expect(resultButtons().map((row) => row.textContent)).toEqual([
            'Budget reviewFinance CommitteeTask',
            'Q4 budget notesDec 6, 2026Note',
            'Third resultFinance CommitteeTask',
        ]);
        expect(screen.getByText('Dec 6, 2026')).toBeTruthy();
    });

    it('SEARCH-B08, B12: Enter opens the best hit and the list filter is a separate action', () => {
        const onOpenHit = vi.fn();
        const onScope = vi.fn();

        renderWithMessages(
            <SearchPalette
                open={true}
                query="budget"
                pending={false}
                hits={[taskHit, noteHit, { ...taskHit, id: 'third', title: 'Third result' }]}
                unavailable={[]}
                scope={{ label: 'Tasks', search: () => {} }}
                onOpenChange={() => {}}
                onQueryChange={() => {}}
                onOpenHit={onOpenHit}
                onScope={onScope}
            />,
        );

        const input = screen.getByRole('searchbox');

        fireEvent.keyDown(input, { key: 'Enter' });
        expect(onOpenHit).toHaveBeenCalledWith(taskHit);
        expect(onScope).not.toHaveBeenCalled();
        fireEvent.click(screen.getByRole('button', { name: /Search in Tasks/u }));
        expect(onScope).toHaveBeenCalledTimes(1);
        fireEvent.keyDown(input, { key: 'ArrowDown' });
        fireEvent.keyDown(input, { key: 'Enter' });
        expect(onOpenHit).toHaveBeenCalledWith(noteHit);
    });

    it('SEARCH-B10: shows recent hits when the query is empty and lets the user clear them', () => {
        const onClearRecent = vi.fn();

        renderWithMessages(
            <SearchPalette
                open={true}
                query=""
                pending={false}
                hits={[]}
                recent={[taskHit, noteHit]}
                unavailable={[]}
                scope={null}
                onOpenChange={() => {}}
                onQueryChange={() => {}}
                onOpenHit={() => {}}
                onClearRecent={onClearRecent}
                onScope={() => {}}
            />,
        );

        expect(screen.getByRole('heading', { name: 'Recent' })).toBeTruthy();
        expect(resultButtons()).toHaveLength(2);
        // SEARCH-B28: a past record is muted until it is the selected row.
        expect(screen.getAllByText('Budget review')[0]?.closest('span')?.className).not.toContain('text-text-muted');
        expect(screen.getByText('Q4 budget notes').closest('span')?.className).toContain('text-text-muted');
        fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
        expect(onClearRecent).toHaveBeenCalledTimes(1);
    });

    it('SEARCH-B14: preserves the keyboard-selected row when late semantic hits insert above it', () => {
        const onOpenHit = vi.fn();
        const semanticHit: SearchHit = {
            module: 'tasks',
            id: '33333333-3333-3333-3333-333333333333',
            title: 'Capital allocation plan',
            subtitle: null,
            href: '/tasks?panel=33333333-3333-3333-3333-333333333333',
            rank: 1,
        };

        let mergeSemantic: () => void = () => {};
        function Harness() {
            const [hits, setHits] = useState<SearchHit[]>([taskHit, noteHit]);
            mergeSemantic = () => setHits([semanticHit, taskHit, noteHit]);
            return (
                <SearchPalette
                    open={true}
                    query="budget"
                    pending={false}
                    hits={hits}
                    unavailable={[]}
                    scope={null}
                    onOpenChange={() => {}}
                    onQueryChange={() => {}}
                    onOpenHit={onOpenHit}
                    onScope={() => {}}
                />
            );
        }

        renderWithMessages(<Harness />);

        const input = screen.getByRole('searchbox');
        // Move selection to noteHit (index 1).
        fireEvent.keyDown(input, { key: 'ArrowDown' });

        // Late semantic response inserts semanticHit at index 0, shifting noteHit to index 2.
        act(() => {
            mergeSemantic();
        });

        // Pressing Enter must still open noteHit, not the shifted index-1 row.
        fireEvent.keyDown(input, { key: 'Enter' });
        expect(onOpenHit).toHaveBeenCalledWith(noteHit);
    });
});

it('SEARCH-B19: keeps direct results visible and expands related excerpts for keyboard navigation', () => {
    const openHit = vi.fn();
    const related = Array.from({ length: 4 }, (_, i) => ({
        ...noteHit,
        id: String(i),
        title: 'Minutes ' + i,
        excerpt: 'Translated passage ' + i,
        related: true,
    }));
    renderWithMessages(
        <SearchPalette
            open
            query="renewal"
            pending={false}
            hits={[taskHit, ...related]}
            unavailable={[]}
            scope={null}
            onOpenChange={vi.fn()}
            onQueryChange={vi.fn()}
            onOpenHit={openHit}
            onScope={vi.fn()}
        />,
    );
    expect(screen.getByText('Related results')).toBeTruthy();
    expect(resultButtons()[1]?.getAttribute('aria-description')).toContain('Translated passage 0');
    expect(screen.queryByRole('button', { name: 'Open Minutes 3' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Show more (1)' }));
    expect(resultButtons()).toHaveLength(5);
    const input = screen.getByRole('searchbox');
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(screen.getByText('Translated passage 3')).toBeTruthy();
    expect(openHit).toHaveBeenCalledWith(related[3]);
    fireEvent.click(screen.getByRole('button', { name: 'Show fewer' }));
    expect(screen.queryByRole('button', { name: 'Open Minutes 3' })).toBeNull();
});

it('SEARCH-B24 removing the selected record requires a new choice before Enter', () => {
    const openHit = vi.fn();
    let removeSelected = () => {};
    function Selection() {
        const [hits, setHits] = useState([taskHit, noteHit]);
        removeSelected = () => setHits([taskHit]);
        return (
            <SearchPalette
                open
                query="budget"
                hits={hits}
                pending={false}
                unavailable={[]}
                scope={null}
                onOpenChange={() => {}}
                onOpenHit={openHit}
                onScope={() => {}}
                onQueryChange={() => {}}
            />
        );
    }
    renderWithMessages(<Selection />);
    const input = screen.getByRole('searchbox');
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    act(removeSelected);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(openHit).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(openHit).toHaveBeenCalledWith(taskHit);
});

it('SEARCH-B26 counts Arabic-Indic digits and ignores vowel marks', () => {
    expect(searchLength('٢٠٢٦')).toBe(4);
    expect(searchLength('مَ')).toBe(1);
});

it('SEARCH-B28 marks every word holding a typed term and opens a result in a new tab on a modified Enter or click', () => {
    const onOpenHit = vi.fn();
    const onOpenHitInNewTab = vi.fn();
    renderWithMessages(
        <SearchPalette
            open
            query="budget review"
            pending={false}
            hits={[{ ...taskHit, excerpt: 'Reviewing the budgets a second time' }, noteHit]}
            unavailable={[]}
            scope={null}
            onOpenChange={() => {}}
            onQueryChange={() => {}}
            onOpenHit={onOpenHit}
            onOpenHitInNewTab={onOpenHitInNewTab}
            onScope={() => {}}
        />,
    );
    const marked = (row: HTMLElement) => [...row.querySelectorAll('mark')].map((mark) => mark.textContent);
    const [, note] = resultButtons();

    expect(marked(resultButtons()[0]!)).toEqual(['Budget', 'review', 'Reviewing', 'budgets']);
    expect(marked(note!)).toEqual(['budget']);

    fireEvent.keyDown(screen.getByRole('searchbox'), { key: 'Enter', ctrlKey: true });
    expect(onOpenHitInNewTab).toHaveBeenCalledWith(expect.objectContaining({ id: taskHit.id }));
    fireEvent.click(note!, { metaKey: true });
    expect(onOpenHitInNewTab).toHaveBeenLastCalledWith(noteHit);
    expect(onOpenHit).not.toHaveBeenCalled();
});

it('SEARCH-B28 narrows the loaded results to one module and names the module on related rows', () => {
    const related = { ...noteHit, id: 'related', title: 'Spending minutes', related: true };
    function Palette() {
        const [query, setQuery] = useState('budget');
        return (
            <SearchPalette
                open
                query={query}
                pending={false}
                hits={[taskHit, noteHit, related]}
                unavailable={[]}
                scope={null}
                onOpenChange={() => {}}
                onQueryChange={setQuery}
                onOpenHit={() => {}}
                onScope={() => {}}
            />
        );
    }
    renderWithMessages(<Palette />);

    expect(resultButtons()).toHaveLength(3);
    expect(screen.getByText('Spending minutes').closest('button')?.textContent).toContain('Note');

    fireEvent.click(screen.getByRole('button', { name: /Tasks/u }));
    expect(resultButtons().map((row) => row.textContent)).toEqual(['Budget reviewFinance CommitteeTask']);
    expect(screen.getByRole('button', { name: /Tasks/u }).getAttribute('aria-pressed')).toBe('true');

    fireEvent.click(screen.getByRole('button', { name: /All/u }));
    expect(resultButtons()).toHaveLength(3);

    // A new phrase starts unfiltered.
    fireEvent.click(screen.getByRole('button', { name: /Notes/u }));
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'budgets' } });
    expect(resultButtons()).toHaveLength(3);
});

it('SEARCH-B29 offers only New tab beside each record and keeps search open', () => {
    const onOpenHitInNewTab = vi.fn();
    const onOpenHit = vi.fn();
    const onOpenChange = vi.fn();
    renderWithMessages(
        <SearchPalette
            open
            query="budget"
            pending={false}
            hits={[taskHit, noteHit]}
            unavailable={[]}
            scope={null}
            onOpenChange={onOpenChange}
            onQueryChange={vi.fn()}
            onScope={vi.fn()}
            onOpenHit={onOpenHit}
            onOpenHitInNewTab={onOpenHitInNewTab}
        />,
    );
    expect(screen.queryByRole('button', { name: /copy link/i })).toBeNull();
    const newTab = screen.getByRole('button', { name: 'New tab for Q4 budget notes' });
    fireEvent.focus(newTab);
    expect(screen.getByRole('button', { name: 'Open Q4 budget notes', current: true })).toBeTruthy();
    fireEvent.click(newTab);
    expect(onOpenHitInNewTab).toHaveBeenCalledWith(noteHit);
    expect(onOpenHit).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalled();
});

it('SEARCH-B32 places the record type after the text on direct and related results', () => {
    const hits = [
        taskHit,
        noteHit,
        { ...taskHit, module: 'kpis', related: true },
        { ...taskHit, module: 'committees', kind: 'decisions', related: true },
        { ...taskHit, module: 'committees', related: true },
    ];
    renderWithMessages(
        <SearchPalette
            open
            query="budget"
            pending={false}
            hits={hits}
            unavailable={[]}
            scope={null}
            onOpenChange={vi.fn()}
            onQueryChange={vi.fn()}
            onScope={vi.fn()}
            onOpenHit={vi.fn()}
        />,
    );
    expect(resultButtons().map((row) => row.lastElementChild?.textContent)).toEqual([
        'Task',
        'Note',
        'KPI',
        'Decision',
        'Committee',
    ]);
});

it('SEARCH-B30 mobile opens a filtered result in one tap', () => {
    const open = vi.fn();
    renderWithMessages(
        <SearchPalette
            open
            compact
            query="budget"
            pending={false}
            hits={[taskHit, noteHit]}
            unavailable={[]}
            scope={null}
            onOpenChange={vi.fn()}
            onQueryChange={vi.fn()}
            onOpenHit={open}
            onScope={vi.fn()}
        />,
    );
    fireEvent.click(screen.getByRole('button', { name: /Notes/u }));
    expect(screen.queryByRole('complementary')).toBeNull();
    expect(resultButtons()).toHaveLength(1);
    expect(open).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Open Q4 budget notes', current: true }));
    expect(open).toHaveBeenCalledWith(noteHit);
});

it.each([
    ['موظف', 'Employee satisfaction survey', 'Publish the new employee welcome pack', ['Employee', 'employee']],
    ['المُوظَّفين', 'Staff training schedule', 'Coordinate with the HR team', ['Staff']],
    ['employee', 'استبيان رضا الموظفين', 'تَدريب المُوَظَّفَات الجدد', ['الموظفين', 'المُوَظَّفَات']],
    ['employees', 'تدريب للموظفين', 'رضا الموظف', ['للموظفين', 'الموظف']],
    ['employee', 'Employee handbook', 'The employer has staff', ['Employee']],
    ['موظف', 'Stafford', 'Employment opportunities', []],
])('SEARCH-B33 highlights whole bilingual words for %s in %s', (query, title, excerpt, expected) => {
    renderWithMessages(
        <SearchPalette
            open
            query={query}
            pending={false}
            hits={[{ ...noteHit, title, excerpt, related: true }]}
            unavailable={[]}
            scope={null}
            onOpenChange={vi.fn()}
            onQueryChange={vi.fn()}
            onScope={vi.fn()}
            onOpenHit={vi.fn()}
        />,
    );
    expect(Array.from(resultButtons()[0]!.querySelectorAll('mark'), (mark) => mark.textContent)).toEqual(expected);
});

it('SEARCH-B33 uses translation evidence only on the record that supplied it', () => {
    const hit = { ...noteHit, title: 'Policy update', excerpt: 'The new policy', related: true };
    renderWithMessages(
        <SearchPalette
            open
            query="سياسة"
            pending={false}
            hits={[
                { ...hit, highlights: ['policy'] },
                { ...hit, id: 'other' },
            ]}
            unavailable={[]}
            scope={null}
            onOpenChange={vi.fn()}
            onQueryChange={vi.fn()}
            onScope={vi.fn()}
            onOpenHit={vi.fn()}
        />,
    );
    expect(resultButtons().map((row) => row.querySelectorAll('mark').length)).toEqual([2, 0]);
});
