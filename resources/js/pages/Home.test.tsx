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
    done_today: 0,
    overdue: { items: [], count: 0, stale: 0 },
    waiting: { items: [], count: 0 },
    kpis: { items: [], count: 0 },
    decisions: { items: [], count: 0 },
    week: [{ date: today, count: 0 }],
    trends: { today: [0, 0], overdue: [0, 0], waiting: [0, 0], kpis: [0, 0] },
};

function waitingTask(changes: Partial<Task> = {}): Task {
    return {
        id: 'w1',
        revision: 1,
        title: 'Await vendor quote',
        description: null,
        status: 'waiting_on',
        priority: null,
        due_date: null,
        band: 'nodate',
        owner: null,
        ...changes,
    };
}

function mount(changes: Partial<HomeSummary> = {}) {
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <Home home={{ ...empty, ...changes }} today={today} />
        </ToastHost>,
    );
}

it('HOME-B02: a clear day offers shortcuts and explains empty filters', () => {
    mount();
    expect(screen.getByText('Your day is clear')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Write a note' }).getAttribute('href')).toBe('/notes?new=1');
    expect(screen.getByRole('link', { name: 'Add person' }).getAttribute('href')).toBe('/people?new=1');
    expect(screen.getByRole('link', { name: 'Browse KPIs' }).getAttribute('href')).toBe('/kpis?view=all');
    fireEvent.click(screen.getByRole('button', { name: /Overdue/ }));
    expect(screen.getByText('Nothing overdue')).toBeTruthy();
});

it('HOME-B14: all seven dates stay available in an empty week', () => {
    mount({ week: Array.from({ length: 7 }, (_, i) => ({ date: `2026-12-${14 + i}`, count: 0 })) });
    const days = screen.getAllByRole('link', { name: /none/ });
    expect(days).toHaveLength(7);
    expect(days[0].getAttribute('aria-current')).toBe('date');
});

it('HOME-B07: starts with follow-ups when only waiting work remains and switches in place', () => {
    mount({ waiting: { count: 2, items: [waitingTask({ id: 'w1', title: 'Await vendor quote' })] } });
    expect(screen.queryByText('Quick actions')).toBeNull();
    expect(screen.getByRole('link', { name: /Await vendor quote/ }).getAttribute('href')).toBe(
        '/tasks?view=all&panel=w1',
    );
    fireEvent.click(screen.getByRole('button', { name: /KPIs to review/ }));
    expect(screen.getAllByText('Await vendor quote')).toHaveLength(1);
    expect(screen.getByText('No KPIs need review')).toBeTruthy();
});

it('HOME-B15: the briefing identifies each section link', () => {
    mount({ waiting: { count: 1, items: [waitingTask()] } });
    expect(screen.getByRole('link', { name: /View all · Follow-ups/ }).getAttribute('href')).toBe(
        '/tasks?view=waiting',
    );
});

it('HOME-B15: follow-ups move between the briefing and supporting panels without duplication', () => {
    mount({ waiting: { count: 1, items: [waitingTask()] } });
    const followUps = () => screen.getByRole('link', { name: /View all · Follow-ups/ });
    expect(followUps().closest('#briefing')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /KPIs to review/ }));
    expect(followUps().closest('#briefing')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Follow-ups/ }));
    expect(followUps().closest('#briefing')).toBeTruthy();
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

it('HOME-B14: an empty week names no busiest day', () => {
    mount();
    expect(screen.queryByText('Busiest day')).toBeNull();
});

it('HOME-B19 HOME-B22: progress counts completed work against everything due today, and says when nothing is', () => {
    mount({ done_today: 3, today: { items: [], count: 1, stale: 0 } });
    expect(screen.getByText('75%')).toBeTruthy();
    expect(screen.getByText('3 of 4 tasks complete')).toBeTruthy();
    cleanup();
    mount();
    expect(screen.queryByText('Daily progress')).toBeNull();
    expect(screen.getByText('Nothing due today')).toBeTruthy();
    expect(screen.getByText('Your day is open')).toBeTruthy();
    cleanup();
    mount({ overdue: { items: [], count: 2, stale: 0 } });
    expect(screen.getByText('Nothing due today')).toBeTruthy();
    expect(screen.queryByText('Your day is open')).toBeNull();
});

it('HOME-B21: finishing today closes the ring on a check and celebrates once a day', () => {
    localStorage.removeItem('enan.home.celebrated');
    try {
        const celebrating = () => document.querySelector('.home-dial[data-celebrating]');
        mount({ done_today: 1, today: { items: [], count: 1, stale: 0 } });
        expect(celebrating()).toBeNull();
        cleanup();
        mount({ done_today: 2 });
        expect(screen.getByText("Today's tasks are done")).toBeTruthy();
        expect(screen.getByText('2 of 2 tasks complete')).toBeTruthy();
        expect(screen.getByText('100%')).toBeTruthy();
        expect(celebrating()).toBeTruthy();
        cleanup();
        mount({ done_today: 2 });
        expect(document.querySelector('.home-dial-check')).toBeTruthy();
        expect(celebrating()).toBeNull();
    } finally {
        localStorage.removeItem('enan.home.celebrated');
    }
});

it('HOME-B14: a day in the workload chart links to just that date', () => {
    mount({
        week: [
            { date: today, count: 0 },
            { date: '2026-12-15', count: 3 },
        ],
    });
    const day = screen.getByRole('link', { name: 'Tuesday, December 15, 2026 · 3 due' });
    expect(day.getAttribute('href')).toBe('/tasks?view=all&due=2026-12-15');
    expect(day.hasAttribute('data-peak')).toBe(true);
    expect(screen.getByRole('link', { name: /none/ }).hasAttribute('data-peak')).toBe(false);
    expect(screen.getByRole('link', { name: /Busiest day/ }).getAttribute('href')).toBe(
        '/tasks?view=all&due=2026-12-15',
    );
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
    const waitingDueToday = waitingTask({ id: '3', title: 'متابعة العرض', due_date: today, band: 'today' });
    const home = {
        ...empty,
        today: { items: [task], count: 1, stale: 0 },
        overdue: { items: [late], count: 1, stale: 0 },
        waiting: { items: [waitingDueToday], count: 1 },
    };
    render(
        <IntlProvider locale="ar-u-nu-latn" messages={ar} timeZone="UTC">
            <ToastHost label="التنبيهات" closeLabel="إغلاق">
                <Home today={today} home={home} />
            </ToastHost>
        </IntlProvider>,
    );
    expect(screen.getByText('لديك مهمة مستحقة اليوم ومهمة متأخرة.')).toBeTruthy();
    expect(screen.getByText('مستحقة اليوم')).toBeTruthy();
    const panels = document.getElementById('briefing')?.parentElement;
    expect(panels?.hasAttribute('data-cascade')).toBe(true);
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
    expect(panels?.hasAttribute('data-cascade')).toBe(false);
});

it('HOME-B17: pending decisions link directly to the committee record and replace the all-clear message', () => {
    mount({
        decisions: {
            count: 1,
            items: [
                {
                    id: 'd1',
                    committee_id: 'c1',
                    committee_name: 'Finance',
                    title: 'Approve budget',
                    decision_date: '2026-11-01',
                },
            ],
        },
    });
    expect(screen.queryByText('Nothing needs you today.')).toBeNull();
    expect(screen.getByRole('link', { name: /Approve budget/ }).getAttribute('href')).toBe(
        '/committees?view=all&panel=c1#decision-d1',
    );
    expect(screen.queryByRole('heading', { name: 'Follow-ups' })).toBeNull();
});

it('HOME-B18: key follow-ups stay visible beside priorities and move to focus without duplication', () => {
    const task: Task = {
        id: '1',
        revision: 1,
        title: 'Review forecast',
        description: null,
        status: 'inbox',
        priority: null,
        due_date: today,
        band: 'today',
        owner: null,
    };
    mount({
        today: { items: [task], count: 1, stale: 0 },
        waiting: { count: 1, items: [waitingTask({ title: 'Follow up with legal' })] },
    });
    expect(screen.getByText(task.title)).toBeTruthy();
    expect(screen.getByText('Follow up with legal')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Follow-ups/ }));
    expect(screen.getAllByText('Follow up with legal')).toHaveLength(1);
    expect(screen.queryByText(task.title)).toBeNull();
});

it('HOME-B18: an old KPI reading stays distinct from a current result', () => {
    mount({
        kpis: {
            count: 1,
            items: [
                {
                    id: 'revenue',
                    name: 'Revenue',
                    revision: 1,
                    direction: 'higher',
                    unit: 'sar',
                    frequency: 'monthly',
                    category: null,
                    objective_id: null,
                    objective_name: null,
                    objective_deleted: false,
                    owner: null,
                    sort_order: 0,
                    reminders_enabled: false,
                    updated_at: today,
                    deleted_at: null,
                    deleted_op_id: null,
                    meta: {
                        status: 'stale',
                        current: 80,
                        current_date: '2026-10-01',
                        value: null,
                        percent_change: null,
                        effective_target: 100,
                        effective_target_period: { year: 2026, period: 12 },
                        achievement: null,
                    },
                },
            ],
        },
    });
    expect(screen.getByText(/Last reading 80 SAR/)).toBeTruthy();
    expect(screen.queryByText('Actual 80 SAR')).toBeNull();
    expect(screen.getByText('Target 100 SAR')).toBeTruthy();
    expect(screen.getAllByRole('link', { name: /Revenue/ })).toHaveLength(1);
});

it('HOME-B10: waiting rows show task title, owner or unassigned fallback, lateness/due date, and completion check', () => {
    mount({
        waiting: {
            count: 3,
            items: [
                waitingTask({
                    id: 'w-late',
                    title: 'Review contract draft',
                    due_date: '2026-12-11',
                    band: 'overdue',
                    owner: {
                        id: 'p1',
                        name: 'Wajd',
                        full_name: 'Wajd Al-Ammar',
                        color_hue: 210,
                        initials: 'WA',
                        deleted: false,
                    },
                }),
                waitingTask({
                    id: 'w-soon',
                    title: 'Confirm Q1 budget',
                    due_date: '2026-12-21',
                    band: 'later',
                    owner: {
                        id: 'p2',
                        name: 'Talal',
                        full_name: 'Talal Al-Subaie',
                        color_hue: 300,
                        initials: 'TA',
                        deleted: false,
                    },
                    committee: { id: 'c1', name: 'Finance', status: 'active', deleted: false },
                }),
                waitingTask({
                    id: 'w-trashed',
                    title: 'Clarify vendor scope',
                    owner: {
                        id: 'p3',
                        name: 'Former',
                        full_name: 'Former Member',
                        color_hue: null,
                        initials: null,
                        deleted: true,
                    },
                }),
            ],
        },
    });

    expect(screen.getByRole('link', { name: /Review contract draft/ }).getAttribute('href')).toBe(
        '/tasks?view=all&panel=w-late',
    );
    expect(screen.getByText('Wajd')).toBeTruthy();
    expect(screen.getByText(/3 days/)).toBeTruthy();
    expect(screen.getByText('Talal')).toBeTruthy();
    expect(screen.getByText('Finance')).toBeTruthy();
    expect(screen.getByText('No one assigned')).toBeTruthy();
    expect(screen.queryByText('Former')).toBeNull();
});
