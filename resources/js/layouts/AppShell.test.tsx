import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { useCallback, type ComponentPropsWithRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import en from '../../lang/en.json';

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
        url: '/tasks',
        props: {
            name: 'Enan',
            user: { name: 'Ali', email: 'ali@example.com', can_administer: false },
            theme: 'dark',
            wallpaper: 'none',
            ai_enabled: shellState.aiEnabled,
            numerals: 'western',
            locale: 'en',
            dir: 'ltr',
            messages: en,
            nav: { tasks: 2, notifications: 1 },
        },
    }),
    usePoll: (interval: number, options: () => PollOptions) => {
        poll.interval = interval;
        poll.options = options;
    },
}));

afterEach(() => {
    cleanup();
    poll.interval = 0;
    poll.options = null;
    shellState.aiEnabled = false;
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
    fireEvent.click(sidebar.getByRole('button', { name: 'Collapse navigation' }));
    expect(within(sidebar.getByRole('navigation')).getAllByRole('link')).toHaveLength(6);
    expect(sidebar.getByRole('link', { name: /Tasks/ }).getAttribute('aria-current')).toBe('page');
    expect(sidebar.getByRole('link', { name: 'People' }).getAttribute('href')).toBe('/people');
    fireEvent.click(sidebar.getByRole('button', { name: 'Expand navigation' }));
    expect(sidebar.getByRole('button', { name: 'Collapse navigation' }).getAttribute('aria-expanded')).toBe('true');
});

it('NOTIF-B04: the top bar keeps unread notifications and the named account available with navigation collapsed', () => {
    render(
        <AppShell>
            <p>Home</p>
        </AppShell>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Collapse navigation' }));
    const bar = within(screen.getByRole('banner'));
    expect(bar.getByRole('button', { name: 'Notifications, one unread' })).toBeTruthy();
    expect(bar.getByRole('button', { name: 'Account, Ali' }).textContent).toContain('Ali');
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
