import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';

import { KpiMove } from './KpiMove';
import type { Kpi } from './types';
import en from '../../../lang/en.json';

const act_ = vi.hoisted(() => vi.fn<(method: string, url: string, data?: Record<string, unknown>) => Promise<void>>());

vi.mock('@/entity/adapter/useAction', () => ({ useAction: () => act_ }));

const kpi = (id: string, name: string) => ({ id, name, objective_id: 'o' }) as Kpi;
const cash = kpi('a', 'Cash');
const debt = kpi('b', 'Debt');
const risk = kpi('c', 'Risk');

function Tiles({ items }: { items: Kpi[] }) {
    return (
        <ToastHost label="Notifications" closeLabel="Close">
            {items.map((item) => (
                <KpiMove key={item.id} kpi={item} items={items} />
            ))}
        </ToastHost>
    );
}

// The catalog wraps every render, so a rerender keeps it.
const mount = (items: Kpi[]) =>
    render(<Tiles items={items} />, {
        wrapper: ({ children }: { children: ReactNode }) => (
            <IntlProvider locale="en" messages={en} timeZone="UTC">
                {children}
            </IntlProvider>
        ),
    });

const press = async (name: string) => {
    const button = screen.getByRole('button', { name });

    button.focus();
    await act(async () => {
        fireEvent.click(button);
    });
};

beforeEach(() => act_.mockReset().mockResolvedValue());
afterEach(cleanup);

describe('KpiMove', () => {
    it('KPIS-B27: a move is saved, and Undo puts the two KPIs back', async () => {
        mount([cash, debt, risk]);

        await press('Move Debt one place later');
        expect(act_).toHaveBeenLastCalledWith('put', '/kpis/order', { ids: ['c', 'b'] });

        await press('Undo');
        expect(act_).toHaveBeenLastCalledWith('put', '/kpis/order', { ids: ['b', 'c'] });
    });

    it('KPIS-B27: focus stays on the pressed button of the tile that moved', async () => {
        const view = mount([cash, debt, risk]);

        await press('Move Cash one place later');
        view.rerender(<Tiles items={[debt, cash, risk]} />);

        expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Move Cash one place later' }));
    });

    it('KPIS-B27: at the end of its objective the focus goes to the other button', async () => {
        const view = mount([cash, debt, risk]);

        await press('Move Debt one place later');
        view.rerender(<Tiles items={[cash, risk, debt]} />);

        expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Move Debt one place earlier' }));
    });
});
