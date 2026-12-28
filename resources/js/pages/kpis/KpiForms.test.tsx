import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreateKpi } from './CreateKpi';
import { KpiDetail } from './KpiDetail';
import { KpiReadings } from './KpiReadings';
import { KpiTargets } from './KpiTargets';
import type { KpiRecord } from './types';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

const act = vi.hoisted(() => vi.fn<(method: string, url: string, data?: object) => Promise<void>>());
vi.mock('@/entity/adapter/useAction', async () => ({
    SaveError: (await import('@/entity/core/save-queue')).SaveError,
    useAction: () => act,
}));

beforeEach(() => {
    posted.mockReset();
    act.mockReset().mockResolvedValue(undefined);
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
    const sent = (period: number, target_value: number | null) => [
        'put',
        '/kpis/a/targets',
        { items: [{ year: 2026, period, target_value }] },
    ];

    it('KPIS-B08: a target saves when its field is left, and a cleared one is taken back', async () => {
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);

        expect((screen.getByLabelText('Q1') as HTMLInputElement).value).toBe('40');
        fireEvent.blur(screen.getByLabelText('Q1'));

        fireEvent.change(screen.getByLabelText('Q2'), { target: { value: '' } });
        fireEvent.blur(screen.getByLabelText('Q2'));
        fireEvent.change(screen.getByLabelText('Q3'), { target: { value: '62.5' } });
        screen.getByLabelText('Q3').focus();
        fireEvent.keyDown(screen.getByLabelText('Q3'), { key: 'Enter' });

        expect(await screen.findByText('Saved')).toBeTruthy();
        expect(act.mock.calls).toEqual([sent(2, null), sent(3, 62.5)]);
    });

    it('KPIS-B08: what is not a number is marked, not sent, and holds the year', () => {
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
        const field = screen.getByLabelText('Q1') as HTMLInputElement;

        fireEvent.change(field, { target: { value: 'abc' } });
        fireEvent.blur(field);

        expect(screen.getByText('Check the entered values.')).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: 'Previous year' }));
        expect(screen.getByText('2026')).toBeTruthy();

        fireEvent.keyDown(field, { key: 'Escape' });
        expect(field.value).toBe('40');
        expect(act).not.toHaveBeenCalled();
    });

    it('KPIS-B08: a save that fails keeps what was typed and says so', async () => {
        act.mockRejectedValue(new Error('offline'));
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
        const field = screen.getByLabelText('Q1') as HTMLInputElement;

        fireEvent.change(field, { target: { value: '45' } });
        fireEvent.blur(field);

        expect(await screen.findByRole('alert')).toBeTruthy();
        expect(field.value).toBe('45');
    });

    it('KPIS-B08: a failed save stays marked while another field saves, and goes again with it', async () => {
        act.mockRejectedValueOnce(new Error('offline')).mockRejectedValueOnce(new Error('offline'));
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
        const type = (label: string, value: string) => {
            fireEvent.change(screen.getByLabelText(label), { target: { value } });
            fireEvent.blur(screen.getByLabelText(label));
        };

        type('Q1', '45');
        expect(await screen.findByText('Not saved')).toBeTruthy();

        // The second save fails for Q2 and succeeds for Q1.
        type('Q2', '55');
        await waitFor(() => expect(act).toHaveBeenCalledTimes(3));
        expect(await screen.findByText('Not saved')).toBeTruthy();
        expect(screen.getByLabelText('Q2').getAttribute('aria-invalid')).toBe('true');
        expect(screen.getByLabelText('Q1').getAttribute('aria-invalid')).not.toBe('true');
        expect(screen.queryByText('Saved')).toBeNull();

        type('Q3', '65');
        expect(await screen.findByText('Saved')).toBeTruthy();
        expect(screen.queryByText('Not saved')).toBeNull();
        expect(act.mock.calls).toEqual([sent(1, 45), sent(2, 55), sent(1, 45), sent(3, 65), sent(2, 55)]);
    });

    it.each(['after', 'before'])(
        'KPIS-B08: a target mistyped %s its save fails is not sent again, so it is never removed',
        async (when) => {
            let fail: (error: Error) => void = () => {};
            act.mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
            renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
            const type = (label: string, value: string) => {
                fireEvent.change(screen.getByLabelText(label), { target: { value } });
                fireEvent.blur(screen.getByLabelText(label));
            };
            const failed = async () => {
                fail(new Error('offline'));
                await waitFor(() => expect(screen.queryByText('Saving…')).toBeNull());
            };

            type('Q1', '45');
            await waitFor(() => expect(act).toHaveBeenCalledTimes(1));
            if (when === 'after') {
                await failed();
                type('Q1', 'abc');
            } else {
                type('Q1', 'abc');
                await failed();
            }
            type('Q2', '55');
            await waitFor(() => expect((screen.getByLabelText('Q2') as HTMLInputElement).value).not.toBe('55'));
            // Anything lined up behind the second save has gone by now.
            await waitFor(() => expect(screen.queryByText('Saving…')).toBeNull());

            expect(act.mock.calls).toEqual([sent(1, 45), sent(2, 55)]);
            expect(screen.getByText('Check the entered values.')).toBeTruthy();
        },
    );

    it('KPIS-B08: a correction that saves clears the mark of the save that failed before it', async () => {
        let fail: (error: Error) => void = () => {};
        act.mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
        const field = screen.getByLabelText('Q1');

        fireEvent.change(field, { target: { value: '45' } });
        fireEvent.blur(field);
        await waitFor(() => expect(act).toHaveBeenCalledTimes(1));
        fireEvent.change(field, { target: { value: '46' } });
        fireEvent.blur(field);
        fail(new Error('offline'));

        expect(await screen.findByText('Saved')).toBeTruthy();
        expect(screen.queryByText('Not saved')).toBeNull();
        expect(act.mock.calls).toEqual([sent(1, 45), sent(1, 46)]);
    });

    it('KPIS-B08: a late failure leaves a target that has since saved unmarked', async () => {
        let fail: (error: Error) => void = () => {};
        act.mockResolvedValueOnce(undefined).mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
        renderWithMessages(<KpiTargets kpi={kpi} today="2026-08-10" editable={true} />);
        const field = screen.getByLabelText('Q1');

        // Left twice before the first answer, so the same figure is sent twice.
        fireEvent.change(field, { target: { value: '45' } });
        fireEvent.blur(field);
        fireEvent.blur(field);
        await waitFor(() => expect(act).toHaveBeenCalledTimes(2));
        await waitFor(() => expect((field as HTMLInputElement).value).toBe('40'));
        fail(new Error('offline'));

        await waitFor(() => expect(screen.queryByText('Saving…')).toBeNull());
        expect(screen.queryByText('Not saved')).toBeNull();
        expect(field.getAttribute('aria-invalid')).toBeNull();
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
        expect(screen.queryByRole('textbox')).toBeNull();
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

    it('KPIS-B09: a date the server refuses is marked on the date itself', () => {
        renderWithMessages(<KpiReadings kpi={{ ...kpi, readings: [] }} today="2026-08-10" editable={true} />);

        fireEvent.click(screen.getByRole('button', { name: 'Add a reading' }));
        fireEvent.change(screen.getByLabelText('Reading'), { target: { value: '12' } });
        server.errors = { reading_date: 'too_early' };
        fireEvent.click(screen.getByRole('button', { name: 'Add reading' }));

        expect(screen.getByRole('alert').textContent).toBe('Check the entered values.');
        expect(screen.queryByRole('button', { name: 'Overwrite it' })).toBeNull();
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

describe('KpiDetail', () => {
    it('KPIS-B03: selecting a period with no target shows a hint and opens Targets for that year', () => {
        const detail = {
            ...kpi,
            revision: 1,
            category: null,
            objective_id: null,
            objective_name: null,
            objective_deleted: false,
            owner: null,
            sort_order: 0,
            reminders_enabled: true,
            updated_at: '2026-12-20T00:00:00Z',
            deleted_op_id: null,
            notes: null,
            created_at: '2026-01-01T00:00:00Z',
            meta: {
                current: 16.8,
                current_date: '2026-12-20',
                value: 16.8,
                percent_change: null,
                effective_target: 18,
                effective_target_period: { year: 2026, period: 4 },
                status: 'near_target',
                achievement: 0.93,
            },
            targets: [
                { id: 't1', year: 2026, period: 1, target_value: 18 },
                { id: 't2', year: 2026, period: 2, target_value: 18 },
                { id: 't3', year: 2026, period: 3, target_value: 18 },
                { id: 't4', year: 2026, period: 4, target_value: 18 },
            ],
            readings: [
                { id: 'r4', revision: 1, reading_date: '2026-12-20', value: 16.8, note: null, future: false },
                { id: 'r3', revision: 1, reading_date: '2026-08-20', value: 17.2, note: null, future: false },
                { id: 'r2', revision: 1, reading_date: '2026-05-20', value: 17.0, note: null, future: false },
                { id: 'r1', revision: 1, reading_date: '2026-02-20', value: 16.5, note: null, future: false },
            ],
            periods: [
                { year: 2026, period: 3, value: 17.2, target: 18, achievement: 0.96, status: 'near_target' },
                { year: 2026, period: 4, value: 16.8, target: 18, achievement: 0.93, status: 'near_target' },
                { year: 2027, period: 1, value: 16.8, target: null, achievement: null, status: 'no_target' },
            ],
            history: [
                { year: 2026, period: 1, value: 16.5, target: 18, achievement: 0.92, status: 'near_target' },
                { year: 2026, period: 2, value: 17.0, target: 18, achievement: 0.94, status: 'near_target' },
                { year: 2026, period: 3, value: 17.2, target: 18, achievement: 0.96, status: 'near_target' },
                { year: 2026, period: 4, value: 16.8, target: 18, achievement: 0.93, status: 'near_target' },
            ],
            activity: [],
            comments: [],
            can_comment: false,
            can_edit: true,
            can_delete: true,
            can_set_targets: true,
            max_pinned_comments: 1,
        } as unknown as KpiRecord;

        const page = (direction: 'higher' | 'lower') => (
            <ToastHost label="Notifications" closeLabel="Close">
                <KpiDetail
                    kpi={{ ...detail, direction }}
                    today="2026-12-20"
                    people={[]}
                    objectives={[]}
                    api={{ save: () => {}, remove: () => {}, restore: () => {}, state: 'idle' } as never}
                />
            </ToastHost>
        );
        const { container } = renderWithMessages(page('higher'));

        fireEvent.click(screen.getByRole('radio', { name: 'Q1 2027' }));

        expect(container.querySelector('[data-track]')).toBeTruthy();
        expect(screen.getByText('N/A')).toBeTruthy();
        expect(screen.getByText('Set a target for Q1 2027 to measure progress.')).toBeTruthy();
        // The trend reaches Q1 2027 and keeps every quarter before it.
        expect(screen.getByRole('rowheader', { name: 'Q1 2027' }).getAttribute('aria-current')).toBe('true');
        expect(screen.getByRole('rowheader', { name: 'Q1 2026' })).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: 'Set target' }));

        const targetsFold = screen.getByText('Targets').closest('details');
        expect(targetsFold?.open).toBe(true);
        expect(screen.getByText('2027')).toBeTruthy();
        expect(document.activeElement).toBe(screen.getByLabelText('Q1'));

        // KPIS-B07: only a measure meant to go down says so: under the gauge, over the trend and in its key.
        cleanup();
        const higher = renderWithMessages(page('higher')).container;
        const shown = (root: HTMLElement) => [...root.querySelectorAll('.lucide-trending-down')].length;
        expect(shown(higher)).toBe(0);
        cleanup();
        expect(shown(renderWithMessages(page('lower')).container)).toBe(3);
    });

    it('KPIS-B03: hides the set-target action for viewers who cannot set targets', () => {
        const detail = {
            ...kpi,
            revision: 1,
            category: null,
            objective_id: null,
            objective_name: null,
            objective_deleted: false,
            owner: null,
            sort_order: 0,
            reminders_enabled: true,
            updated_at: '2026-12-20T00:00:00Z',
            deleted_op_id: null,
            notes: null,
            created_at: '2026-01-01T00:00:00Z',
            meta: {
                current: 16.8,
                current_date: '2026-12-20',
                value: 16.8,
                percent_change: null,
                effective_target: 18,
                effective_target_period: { year: 2026, period: 4 },
                status: 'near_target',
                achievement: 0.93,
            },
            targets: [{ id: 't4', year: 2026, period: 4, target_value: 18 }],
            readings: [{ id: 'r4', revision: 1, reading_date: '2026-12-20', value: 16.8, note: null, future: false }],
            periods: [
                { year: 2026, period: 3, value: null, target: null, achievement: null, status: 'no_data' },
                { year: 2026, period: 4, value: 16.8, target: 18, achievement: 0.93, status: 'near_target' },
                { year: 2027, period: 1, value: 16.8, target: null, achievement: null, status: 'no_target' },
            ],
            history: [{ year: 2026, period: 4, value: 16.8, target: 18, achievement: 0.93, status: 'near_target' }],
            activity: [],
            comments: [],
            can_comment: false,
            can_edit: false,
            can_delete: false,
            can_set_targets: false,
            max_pinned_comments: 1,
        } as unknown as KpiRecord;

        renderWithMessages(
            <ToastHost label="Notifications" closeLabel="Close">
                <KpiDetail
                    kpi={detail}
                    today="2026-12-20"
                    people={[]}
                    objectives={[]}
                    api={{ save: () => {}, remove: () => {}, restore: () => {}, state: 'idle' } as never}
                />
            </ToastHost>,
        );

        fireEvent.click(screen.getByRole('radio', { name: 'Q1 2027' }));

        expect(screen.queryByRole('button', { name: 'Set target' })).toBeNull();
        expect(screen.getAllByText('Not set').length).toBeGreaterThan(0);
        expect(screen.getByText('No target is set for Q1 2027 yet.')).toBeTruthy();
    });

    it('KPIS-B05: carries forward the last reading into gap quarters before a far-future target', () => {
        const detail = {
            ...kpi,
            revision: 1,
            category: null,
            objective_id: null,
            objective_name: null,
            objective_deleted: false,
            owner: null,
            sort_order: 0,
            reminders_enabled: true,
            updated_at: '2026-08-10T00:00:00Z',
            deleted_op_id: null,
            notes: null,
            created_at: '2026-01-01T00:00:00Z',
            meta: {
                current: 16.8,
                current_date: '2026-08-10',
                value: 16.8,
                percent_change: null,
                effective_target: 20,
                effective_target_period: { year: 2027, period: 4 },
                status: 'near_target',
                achievement: 0.84,
            },
            targets: [{ id: 't4', year: 2027, period: 4, target_value: 20 }],
            readings: [
                { id: 'r3', revision: 1, reading_date: '2026-08-10', value: 16.8, note: null, future: false },
                { id: 'r2', revision: 1, reading_date: '2026-05-10', value: 17.0, note: null, future: false },
                { id: 'r1', revision: 1, reading_date: '2026-02-10', value: 16.5, note: null, future: false },
            ],
            periods: [
                { year: 2027, period: 3, value: 16.8, target: null, achievement: null, status: 'no_target' },
                { year: 2027, period: 4, value: 16.8, target: 20, achievement: 0.84, status: 'off_target' },
                { year: 2028, period: 1, value: 16.8, target: null, achievement: null, status: 'no_target' },
            ],
            history: [
                { year: 2026, period: 1, value: 16.5, target: null, achievement: null, status: 'no_target' },
                { year: 2026, period: 2, value: 17.0, target: null, achievement: null, status: 'no_target' },
                { year: 2026, period: 3, value: 16.8, target: null, achievement: null, status: 'no_target' },
                { year: 2026, period: 4, value: 16.8, target: null, achievement: null, status: 'no_target' },
            ],
            activity: [],
            comments: [],
            can_comment: false,
            can_edit: true,
            can_delete: true,
            can_set_targets: true,
            max_pinned_comments: 1,
        } as unknown as KpiRecord;

        renderWithMessages(
            <ToastHost label="Notifications" closeLabel="Close">
                <KpiDetail
                    kpi={detail}
                    today="2026-08-10"
                    people={[]}
                    objectives={[]}
                    api={{ save: () => {}, remove: () => {}, restore: () => {}, state: 'idle' } as never}
                />
            </ToastHost>,
        );

        // Q1 2027 and Q2 2027 fall between history (ends Q4 2026) and periods (starts Q3 2027),
        // and still carry forward 16.8% rather than showing blank cells.
        const q1Row = screen.getByRole('rowheader', { name: 'Q1 2027' }).closest('tr');
        const q2Row = screen.getByRole('rowheader', { name: 'Q2 2027' }).closest('tr');
        expect(q1Row?.textContent).toContain('16.8%');
        expect(q2Row?.textContent).toContain('16.8%');
    });
});
