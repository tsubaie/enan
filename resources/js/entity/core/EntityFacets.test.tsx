import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityFacets } from './EntityFacets';
import type { Facet } from './types';

const facets: Facet[] = [
    {
        key: 'priority',
        label: 'Priority',
        options: [
            { value: '', label: 'All' },
            { value: 'urgent', label: 'Urgent' },
        ],
    },
    { key: 'due', kind: 'date', label: 'Due on', today: '2026-12-03' },
];

afterEach(cleanup);

describe('EntityFacets', () => {
    it('TASKS-B05: shows each facet with the value it holds', () => {
        renderWithMessages(<EntityFacets facets={facets} values={{ priority: 'urgent', due: '' }} change={() => {}} />);

        expect(screen.getByRole('combobox', { name: 'Priority' }).textContent).toContain('Urgent');
        expect(screen.getByRole('button', { name: 'Due on' })).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Clear date' })).toBeNull();
    });

    it('EP-B42: clearing the day reports the facet empty under its own key', () => {
        const change = vi.fn<(key: string, value: string) => void>();

        renderWithMessages(
            <EntityFacets facets={facets} values={{ priority: '', due: '2026-12-06' }} change={change} />,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Clear date' }));

        expect(change).toHaveBeenCalledExactlyOnceWith('due', '');
    });
});
