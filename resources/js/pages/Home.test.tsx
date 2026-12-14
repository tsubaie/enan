import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import ar from '../../lang/ar.json';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

import Home from './Home';
import type { HomeSummary } from './home/types';
import type { Task } from './tasks/types';

vi.mock('@inertiajs/react', async () => ({ ...(await import('@/testing/inertia')), Head: () => null }));
vi.mock('@/entity/adapter/useAction', () => ({ SaveError: Error, useAction: () => async () => {} }));

afterEach(cleanup);

const today = '2026-12-14';
const empty: HomeSummary = {
    today: { items: [], count: 0, stale: 0 },
    overdue: { items: [], count: 0, stale: 0 },
    waiting: { holders: [], count: 0 },
    kpis: { items: [], count: 0 },
    notes: { items: [], count: 0 },
    committees: { items: [], count: 0 },
    week: [{ date: today, count: 0 }],
};

function mount(changes: Partial<HomeSummary> = {}) {
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <Home home={{ ...empty, ...changes }} today={today} />
        </ToastHost>,
    );
}

it('HOME-B07: starts with follow-ups when only waiting work remains and switches in place', () => {
    mount({ waiting: { count: 2, holders: [{ person: null, count: 2, earliest: null, late: 0 }] } });
    expect(screen.getByRole('link', { name: /No one assigned/ }).getAttribute('href')).toBe('/tasks?view=waiting');
    fireEvent.click(screen.getByRole('button', { name: /KPIs to review/ }));
    expect(screen.queryByText('No one assigned')).toBeNull();
    expect(screen.getByText('every KPI on track')).toBeTruthy();
});

it('HOME-B01: counts a task only once after the daily cutoff', () => {
    const task: Task = {
        id: '1',
        revision: 1,
        title: 'Review forecast',
        description: null,
        status: 'inbox',
        priority: null,
        due_date: today,
        band: 'overdue',
        owner: null,
    };
    const band = { count: 1, items: [task], stale: 0 };
    mount({ today: band, overdue: band });
    expect(screen.getByRole('button', { name: '1 Overdue' })).toBeTruthy();
    expect(screen.getByRole('button', { name: '0 Due today' })).toBeTruthy();
    expect(screen.getAllByText(task.title)).toHaveLength(1);
});

it('HOME-B14: a day in the workload chart links to just that date', () => {
    mount({ week: [{ date: '2026-12-15', count: 3 }] });
    expect(screen.getByRole('link', { name: /3 due/ }).getAttribute('href')).toBe('/tasks?view=all&due=2026-12-15');
    expect(screen.getByText('Nothing needs you today.')).toBeTruthy();
});

it('HOME-B07: the Arabic briefing separates due and late tasks and restores both on a second press', () => {
    const task: Task = {
        id: '1',
        revision: 1,
        title: 'اعتماد الخطة',
        description: null,
        status: 'inbox',
        priority: null,
        due_date: today,
        band: 'today',
        owner: null,
    };
    const late: Task = { ...task, id: '2', title: 'مراجعة التقرير', due_date: '2026-12-11', band: 'overdue' };
    const home = {
        ...empty,
        today: { items: [task], count: 1, stale: 0 },
        overdue: { items: [late], count: 1, stale: 0 },
    };
    render(
        <IntlProvider locale="ar-u-nu-latn" messages={ar} timeZone="UTC">
            <ToastHost label="التنبيهات" closeLabel="إغلاق">
                <Home today={today} home={home} />
            </ToastHost>
        </IntlProvider>,
    );
    expect(screen.getByText('لديك مهمة مستحقة اليوم ومهمة متأخرة.')).toBeTruthy();
    const due = screen.getByRole('button', { name: '1 مهام اليوم' });
    fireEvent.click(due);
    expect(screen.queryByText(late.title)).toBeNull();
    expect(screen.getByText(task.title)).toBeTruthy();
    const overdue = screen.getByRole('button', { name: '1 متأخرة' });
    fireEvent.click(overdue);
    expect(screen.queryByText(task.title)).toBeNull();
    expect(screen.getByText(late.title)).toBeTruthy();
    fireEvent.click(overdue);
    expect(screen.getByText(task.title)).toBeTruthy();
    expect(screen.getByText(late.title)).toBeTruthy();
});
