import { cleanup, fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreateKpi } from './CreateKpi';
import { KpiReadings } from './KpiReadings';
import { KpiTargets } from './KpiTargets';
import type { KpiRecord } from './types';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

const kpi = {
    id: 'a',
    name: 'Revenue',
    unit: 'percent',
    direction: 'higher',
    frequency: 'quarterly',
    deleted_at: null,
    targets: [
        { id: 't1', year: 2026, period: 1, target_value: 40 },
        { id: 't2', year: 2026, period: 2, target_value: 50 },
        { id: 't3', year: 2025, period: 4, target_value: 30 },
    ],
} as unknown as KpiRecord;

describe('CreateKpi', () => {
    it('KPIS-B08: a KPI is made from a name, with the defaults a new measure starts from', () => {
        renderWithMessages(<CreateKpi api={{ action: '/kpis', cancel: () => {} }} people={[]} objectives={[]} />);

        fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Revenue' } });
        fireEvent.click(screen.getByRole('radio', { name: 'Lower is better' }));
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/kpis', {
            name: 'Revenue',
            direction: 'lower',
            unit: 'count',
            frequency: 'quarterly',
            category: '',
            owner_id: '',
            reminders_enabled: 'true',
            objective_id: '',
            notes: '',
        });
    });

    it('KPIS-B30: an unticked reminder box is left out of what is sent', () => {
        renderWithMessages(<CreateKpi api={{ action: '/kpis', cancel: () => {} }} people={[]} objectives={[]} />);

        fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Revenue' } });
        fireEvent.click(screen.getByRole('checkbox', { name: 'Remind the owner when a period has no reading' }));
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted.mock.calls[0]?.[1]).not.toHaveProperty('reminders_enabled');
    });
});

describe('KpiTargets', () => {
    it('KPIS-B08: a year is saved in one write, and a cleared period takes its target back', () => {
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);

        expect((screen.getByLabelText('Q1') as HTMLInputElement).value).toBe('40');

        fireEvent.change(screen.getByLabelText('Q2'), { target: { value: '' } });
        fireEvent.change(screen.getByLabelText('Q3'), { target: { value: '62.5' } });
        fireEvent.click(screen.getByRole('button', { name: 'Set year' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/kpis/a/targets', {
            items: [
                { year: 2026, period: 1, target_value: 40 },
                { year: 2026, period: 2, target_value: null },
                { year: 2026, period: 3, target_value: 62.5 },
                { year: 2026, period: 4, target_value: null },
            ],
        });
    });

    it('KPIS-B08: a refused target says to check the values', () => {
        server.errors = { 'items.0.value': 'invalid' };
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);

        fireEvent.change(screen.getByLabelText('Q1'), { target: { value: 'abc' } });
        fireEvent.click(screen.getByRole('button', { name: 'Set year' }));

        expect(screen.getByText('Check the entered values.')).toBeTruthy();
    });

    it('KPIS-B08: the arrows step a year, and the fields show that year', () => {
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);

        fireEvent.click(screen.getByRole('button', { name: 'Previous year' }));

        expect(screen.getByText('2025')).toBeTruthy();
        expect((screen.getByLabelText('Q4') as HTMLInputElement).value).toBe('30');
        expect((screen.getByLabelText('Q1') as HTMLInputElement).value).toBe('');
    });

    it('KPIS-B08: a KPI in the trash shows its targets as a table', () => {
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={false} />);

        expect(screen.getByRole('table', { name: 'Quarterly targets for Revenue' })).toBeTruthy();
        expect(screen.getByText('50%')).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Set year' })).toBeNull();
    });

    it('KPIS-B08: switching frequency from quarterly to monthly resizes draft so months 5-12 are editable', () => {
        function Switchable() {
            const [frequency, setFrequency] = useState<'quarterly' | 'monthly'>('quarterly');

            return (
                <>
                    <button type="button" onClick={() => setFrequency('monthly')}>
                        Switch to monthly
                    </button>
                    <KpiTargets kpi={{ ...kpi, frequency }} today="2026-08-10" editable={true} />
                </>
            );
        }

        renderWithMessages(<Switchable />);
        fireEvent.click(screen.getByRole('button', { name: 'Switch to monthly' }));

        const may = screen.getByLabelText('May') as HTMLInputElement;
        fireEvent.change(may, { target: { value: '75' } });
        expect(may.value).toBe('75');
    });
});

describe('KpiReadings', () => {
    it('KPIS-B09: the history is folded until it is opened, with the add button in view', () => {
        const readings = [3, 2, 1].map((month) => ({
            id: `r${month}`,
            revision: 1,
            reading_date: `2026-0${month}-01`,
            value: month,
            note: null,
            future: false,
        }));
        renderWithMessages(<KpiReadings kpi={{ ...kpi, readings }} today="2026-08-10" editable={true} />);

        expect(screen.queryByRole('table')).toBeNull();
        expect(screen.getByRole('button', { name: 'Add a reading' })).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: /Readings/ }));

        expect(screen.getAllByRole('row')).toHaveLength(4);
    });

    it('KPIS-I01: a date that has a reading is overwritten only when the reader asks for it', () => {
        renderWithMessages(<KpiReadings kpi={{ ...kpi, readings: [] }} today="2026-08-10" editable={true} />);

        fireEvent.click(screen.getByRole('button', { name: 'Add a reading' }));
        fireEvent.change(screen.getByLabelText('Reading'), { target: { value: '12' } });
        server.errors = { reading_date: 'duplicate' };
        fireEvent.click(screen.getByRole('button', { name: 'Add reading' }));

        expect(posted.mock.calls[0]?.[1]).not.toHaveProperty('overwrite');

        server.errors = {};
        fireEvent.click(screen.getByRole('button', { name: 'Overwrite it' }));

        expect(posted.mock.calls[1]?.[1]).toMatchObject({ value: '12', overwrite: 'true' });
    });
});
