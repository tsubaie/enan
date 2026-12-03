import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityBulkBar } from './EntityBulkBar';

const items = [{ id: 'a' }, { id: 'b' }];

afterEach(cleanup);

describe('EntityBulkBar', () => {
    it('says how many rows are selected and turns off an action that does not apply', () => {
        renderWithMessages(
            <EntityBulkBar
                items={items}
                actions={[{ id: 'group', label: 'Group', enabled: (rows) => rows.length > 2, run: async () => {} }]}
                clear={() => {}}
            />,
        );

        expect(screen.getByText('2 selected')).toBeTruthy();
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Group' }).disabled).toBe(true);
    });

    it('EP-B21: an action that asks first runs on Confirm, then clears the selection', async () => {
        const run = vi.fn<(rows: typeof items) => Promise<void>>().mockResolvedValue();
        const clear = vi.fn<() => void>();

        renderWithMessages(
            <EntityBulkBar
                items={items}
                actions={[
                    {
                        id: 'archive',
                        label: 'Archive',
                        confirm: { title: 'Archive these?', description: 'They leave the list.' },
                        run,
                    },
                ]}
                clear={clear}
            />,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Archive' }));
        expect(run).not.toHaveBeenCalled();
        expect(screen.getByRole('dialog', { name: 'Archive these?' })).toBeTruthy();

        await act(async () => {
            fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
        });

        expect(run).toHaveBeenCalledWith(items);
        expect(clear).toHaveBeenCalledOnce();
    });

    it('an action that fails keeps the selection and says so', async () => {
        const clear = vi.fn<() => void>();

        renderWithMessages(
            <EntityBulkBar
                items={items}
                actions={[{ id: 'archive', label: 'Archive', run: () => Promise.reject(new Error('no')) }]}
                clear={clear}
            />,
        );

        await act(async () => {
            fireEvent.click(screen.getByRole('button', { name: 'Archive' }));
        });

        expect(clear).not.toHaveBeenCalled();
        expect(screen.getByRole('alert')).toBeTruthy();
    });
});
