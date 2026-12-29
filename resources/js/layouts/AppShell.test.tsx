import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { useCallback, type ComponentPropsWithRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import en from '../../lang/en.json';

import type { AiBudget } from '@/types/shared';
import { AppShell, useShellPoll } from './AppShell';

type PollOptions = { only: string[]; reset?: string[] };

type HttpExceptionEvent = {
    detail: { response: { status: number; headers: Record<string, string> } };
    preventDefault: () => void;
};

const listeners = vi.hoisted(() => ({
    httpException: new Set<(event: HttpExceptionEvent) => void>(),
}));

const poll = vi.hoisted(() => ({
    interval: 0,
    options: null as null | (() => PollOptions),
}));

const shellState = vi.hoisted(() => ({
    aiEnabled: false,
    assistantChatEnabled: false,
    url: '/tasks',
    aiBudget: null as AiBudget | null,
}));

vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => true }));

vi.mock('@inertiajs/react', () => ({
    Link: (props: ComponentPropsWithRef<'a'>) => <a {...props} />,
    router: {
        on: (name: string, listener: (event: HttpExceptionEvent) => void) => {
            if (name === 'httpException') {
                listeners.httpException.add(listener);
                return () => listeners.httpException.delete(listener);
            }
            return () => {};
        },
        reload: vi.fn(),
        visit: vi.fn(),
    },
    usePage: () => ({
        url: shellState.url,
        props: {
            name: 'Enan',
            user: { name: 'Ali', email: 'ali@example.com', can_administer: false },
            theme: 'dark',
            wallpaper: 'none',
            palette: 'classic',
            accent: 'teal',
            glow: 40,
            ai_enabled: shellState.aiEnabled,
            assistant_chat_enabled: shellState.assistantChatEnabled,
            numerals: 'western',
            locale: 'en',
            dir: 'ltr',
            messages: en,
            nav: { overdue: 2, kpis: 3, notifications: 1, ai_budget: shellState.aiBudget },
        },
    }),
    usePoll: (interval: number, options: () => PollOptions) => {
        poll.interval = interval;
        poll.options = options;
    },
}));

afterEach(() => {
    cleanup();
    localStorage.removeItem('enan.nav.collapsed');
    poll.interval = 0;
    poll.options = null;
    shellState.aiEnabled = false;
    shellState.assistantChatEnabled = false;
    shellState.url = '/tasks';
    listeners.httpException.clear();
});

function PollingPage({ listProp, firstPageOnly }: { listProp: string; firstPageOnly: boolean }) {
    const contribute = useCallback(
        () => (firstPageOnly ? { only: [listProp, 'counts'], reset: [listProp] } : { only: ['counts'] }),
        [listProp, firstPageOnly],
    );

    useShellPoll(contribute);

    return <p>{listProp}</p>;
}

describe('AppShell polling', () => {
    it('EP-B18: folds the active page poll into the shell 60-second poll and restores nav-only on unmount', () => {
        const view = render(
            <AppShell>
                <p>Home</p>
            </AppShell>,
        );

        expect(poll.interval).toBe(60_000);
        expect(poll.options?.()).toEqual({ only: ['nav'] });

        view.rerender(
            <AppShell>
                <PollingPage listProp="tasks" firstPageOnly={true} />
            </AppShell>,
        );
        expect(poll.options?.()).toEqual({ only: ['nav', 'tasks', 'counts'], reset: ['tasks'] });

        view.rerender(
            <AppShell>
                <PollingPage listProp="tasks" firstPageOnly={false} />
            </AppShell>,
        );
        expect(poll.options?.()).toEqual({ only: ['nav', 'counts'] });

        view.rerender(
            <AppShell>
                <PollingPage listProp="notes" firstPageOnly={true} />
            </AppShell>,
        );
        expect(poll.options?.()).toEqual({ only: ['nav', 'notes', 'counts'], reset: ['notes'] });

        view.rerender(
            <AppShell>
                <p>Home</p>
            </AppShell>,
        );
        expect(poll.options?.()).toEqual({ only: ['nav'] });
    });
});

it('HOME-B15: collapsing navigation keeps all six destinations available', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    const sidebar = within(screen.getByRole('complementary'));
    expect(sidebar.getByText('My day')).toBeTruthy();
    expect(sidebar.getByRole('link', { name: /^Tasks\s*2 late$/ })).toBeTruthy();
    expect(sidebar.getByRole('link', { name: /^KPIs\s*3$/ })).toBeTruthy();
    fireEvent.click(sidebar.getByRole('button', { name: 'Collapse navigation' }));
    expect(sidebar.getByText('Committees').className).not.toContain('sr-only');
    expect(within(sidebar.getByRole('navigation')).getAllByRole('link')).toHaveLength(6);
    expect(sidebar.getByRole('link', { name: /Tasks/ }).getAttribute('aria-current')).toBe('page');
    expect(sidebar.getByRole('link', { name: 'People' }).getAttribute('href')).toBe('/people');
    fireEvent.click(sidebar.getByRole('button', { name: 'Expand navigation' }));
    expect(sidebar.getByRole('button', { name: 'Collapse navigation' }).getAttribute('aria-expanded')).toBe('true');
});

it('TASKS-B17, KPIS-B34: the menu counts overdue tasks and the KPIs that need attention', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    const menu = within(screen.getByRole('complementary'));

    expect(menu.getByRole('link', { name: /^Tasks/ }).textContent).toContain('2');
    expect(menu.getByRole('link', { name: /^KPIs/ }).textContent).toContain('3');
});

it('ADMIN-B80: the page takes the saved colours and glow without a reload', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    expect(document.documentElement.dataset.palette).toBe('classic');
    expect(document.documentElement.dataset.accent).toBe('teal');
    expect(document.documentElement.style.getPropertyValue('--glow')).toBe('0.4');
});

it('HOME-B15: the navigation stays collapsed, or expanded, after a reload', () => {
    const page = (
        <AppShell>
            <p>Home</p>
        </AppShell>
    );
    const toggle = (name: string) => within(screen.getByRole('complementary')).getByRole('button', { name });
    render(page);
    fireEvent.click(toggle('Collapse navigation'));
    cleanup();
    render(page);
    fireEvent.click(toggle('Expand navigation'));
    cleanup();
    render(page);
    expect(toggle('Collapse navigation')).toBeTruthy();
});

it('HOME-B16: the top bar adds a task from every page but Tasks, which has its own button', () => {
    const page = (
        <AppShell>
            <p>Home</p>
        </AppShell>
    );
    const add = () => within(screen.getByRole('banner')).queryByRole('link', { name: 'Add task' });
    render(page);
    expect(add()).toBeNull();
    cleanup();
    shellState.url = '/';
    render(page);
    expect(add()?.getAttribute('href')).toBe('/tasks?new=1');
});

it('NOTIF-B04: unread notifications and the account stay available with navigation collapsed', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Collapse navigation' }));
    const bar = within(screen.getByRole('banner'));
    expect(bar.getByRole('button', { name: 'Notifications, one unread' })).toBeTruthy();
    expect(bar.getByRole('button', { name: 'Account, Ali' }).textContent).toContain('Ali');
    const sidebar = within(screen.getByRole('complementary'));
    expect(sidebar.getByRole('button', { name: 'Account, Ali' })).toBeTruthy();
});

it('AI-B21: the menu tells an administrator what AI has cost this month, and against which limit', () => {
    const meter = () => screen.queryByRole('link', { name: /AI this month/ });
    const show = (budget: AiBudget | null) => {
        cleanup();
        shellState.aiBudget = budget;
        render(
            <AppShell>
                <p>Home</p>
            </AppShell>,
        );
    };

    show(null);
    expect(meter()).toBeNull();

    show({ used_micros: 1_630_000, limit_micros: null, approaching_limit: false, limit_reached: false });
    expect(meter()?.getAttribute('aria-label')).toBe('AI this month · $1.63 · No limit set');
    expect(meter()?.getAttribute('href')).toBe('/admin/ai#budget');

    show({ used_micros: 17_000_000, limit_micros: 20_000_000, approaching_limit: true, limit_reached: false });
    expect(meter()?.getAttribute('aria-label')).toBe('AI this month · $17.00 · of $20.00 · Close to limit');

    shellState.aiBudget = null;
});

it('shows a toast notice and cancels Inertia modal on CSRF token mismatch, ignoring other 403s', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );

    const otherPrevent = vi.fn();
    act(() => {
        for (const listener of listeners.httpException) {
            listener({ detail: { response: { status: 403, headers: {} } }, preventDefault: otherPrevent });
        }
    });
    expect(otherPrevent).not.toHaveBeenCalled();

    const csrfPrevent = vi.fn();
    act(() => {
        for (const listener of listeners.httpException) {
            listener({
                detail: { response: { status: 403, headers: { 'x-csrf-error': 'token-mismatch' } } },
                preventDefault: csrfPrevent,
            });
        }
    });
    expect(csrfPrevent).toHaveBeenCalledTimes(1);
    const notices = screen.getByRole('region', { name: en.common.notices });
    expect(within(notices).getByText(en.errors.expired)).toBeTruthy();
});

it('AI-B01, VOICE-B01: hides the header voice capture button while AI is off and shows it when enabled', () => {
    shellState.aiEnabled = false;
    const view = render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    const bar = within(screen.getByRole('banner'));
    expect(bar.queryByRole('button', { name: en.common.voiceCapture })).toBeNull();

    shellState.aiEnabled = true;
    view.rerender(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    expect(bar.getByRole('button', { name: en.common.voiceCapture })).toBeTruthy();
});

it('ASST-B03: hides the sidebar Assistant link while assistant chat is off and shows it when enabled', () => {
    shellState.assistantChatEnabled = false;
    const view = render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    expect(screen.queryByRole('link', { name: en.common.assistant })).toBeNull();

    shellState.assistantChatEnabled = true;
    view.rerender(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    const link = screen.getByRole('link', { name: en.common.assistant });
    expect(link.getAttribute('href')).toBe('/assistant');
});
