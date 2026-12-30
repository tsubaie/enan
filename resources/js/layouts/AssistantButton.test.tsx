import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ComponentPropsWithRef } from 'react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeAll, beforeEach, expect, test, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { useChat } from '@/components/assistant/use-chat';

import en from '../../lang/en.json';
import { AssistantButton } from './AssistantButton';
import { Menu, MenuContent, MenuTrigger } from '@/components/Menu';

import { AskAssistant, PopOutChat, QuickChatProvider, useQuickChat } from './quick-chat';

const page = vi.hoisted(() => ({
    url: '/',
    desktop: true,
    props: {} as Record<string, unknown>,
    visit: vi.fn(),
}));

vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => page.desktop }));
vi.mock('@inertiajs/react', () => ({
    Link: (props: ComponentPropsWithRef<'a'>) => <a {...props} />,
    router: { visit: page.visit, reload: vi.fn() },
    usePage: () => ({
        url: page.url,
        props: {
            user: { name: 'Ali', email: 'ali@example.com' },
            dir: 'ltr',
            locale: 'en',
            assistant_chat_enabled: true,
            assistant_button: true,
            ...page.props,
        },
    }),
}));

const request = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();
const answer = (body: unknown, status = 200) => Promise.resolve(new Response(JSON.stringify(body), { status }));
const summary = { id: 'chat-1', title: 'Budget', context: null, archived_at: null, deleted_at: null };

// The panel is loaded when it is first opened, which on a busy machine outlasts a test's patience.
beforeAll(() => import('./AssistantPanel'));
beforeEach(() => {
    page.url = '/';
    page.desktop = true;
    page.props = {};
    page.visit.mockReset();
    request.mockReset();
    request.mockImplementation((url) => {
        if (url.endsWith('/panel')) return answer({ messages: en, assignees: [], today: '2026-12-29' });
        if (url.endsWith('/messages')) return answer({ code: 'x', message: 'Down' }, 503);
        if (url.endsWith('/threads')) return answer({ thread: summary }, 201);
        return answer({ thread: { ...summary, turns: [] } });
    });
    vi.stubGlobal('fetch', request);
});
afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
});

const App = () => (
    <IntlProvider locale="en" messages={en} timeZone="UTC">
        <ToastHost label="Notices" closeLabel="Close">
            <div className="app-canvas">
                <QuickChatProvider>
                    {page.url.startsWith('/assistant') && <PopOutChat threadId="chat-1" />}
                    <AssistantButton />
                </QuickChatProvider>
            </div>
        </ToastHost>
    </IntlProvider>
);
/** The full page's text box, by the hook the page uses. */
function FullPage() {
    const { view } = useChat({
        draftsOf: 'ali@example.com',
        undone: () => {},
    });

    return <textarea value={view.draft} onChange={(event) => view.onDraftChange(event.target.value)} />;
}
const button = () => screen.getByRole('button', { name: 'Open the Assistant' });

test('ASST-B16: it is not shown on the full page, with chat off, or once put away', () => {
    page.url = '/assistant/chat-1';
    const view = render(<App />);
    expect(screen.queryByRole('button', { name: 'Open the Assistant' })).toBeNull();

    page.url = '/';
    page.props = { assistant_chat_enabled: false };
    view.rerender(<App />);
    expect(screen.queryByRole('button')).toBeNull();

    page.props = { assistant_button: false };
    view.rerender(<App />);
    expect(screen.queryByRole('button')).toBeNull();
});

test('ASST-B16: a drag moves it and opens nothing; a press opens the chat and Esc brings the button back', async () => {
    render(<App />);
    fireEvent.pointerDown(button(), { button: 0, isPrimary: true, pointerId: 1, clientX: 500, clientY: 500 });
    fireEvent.pointerMove(window, { pointerId: 1, clientX: 100, clientY: 100 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 100, clientY: 100 });
    fireEvent.click(button());
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(localStorage.getItem('enan.assistant.corner')).not.toBeNull();

    fireEvent.click(button());
    const composer = await screen.findByRole('textbox');
    await waitFor(() => expect(document.activeElement).toBe(composer));
    fireEvent.keyDown(composer, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button()));
});

test('ASST-B20: on a phone the button goes to the full page, and Back to where the reader was', () => {
    page.desktop = false;
    page.url = '/tasks';
    const view = render(<App />);
    fireEvent.click(button());
    expect(page.visit).toHaveBeenLastCalledWith('/assistant');
    expect(screen.queryByRole('dialog')).toBeNull();

    page.url = '/assistant/chat-1';
    view.rerender(<App />);
    fireEvent.keyDown(window, { key: 'j', code: 'KeyJ', ctrlKey: true });
    expect(page.visit).toHaveBeenLastCalledWith('/tasks');

    page.url = '/tasks';
    view.rerender(<App />);
    expect(screen.queryByRole('dialog')).toBeNull();
});

test('ASST-B16: the shortcut opens and closes the chat, on an Arabic keyboard and with the button put away', async () => {
    page.props = { assistant_button: false };
    render(<App />);
    fireEvent.keyDown(window, { key: 'ت', code: 'KeyJ', ctrlKey: true });
    expect(await screen.findByRole('dialog')).toBeTruthy();
    fireEvent.keyDown(window, { key: 'ت', code: 'KeyJ', ctrlKey: true });
    expect(screen.queryByRole('dialog')).toBeNull();
});

test('ASST-B16: a question from a page with a record open is about that record, and its chat has a full page', async () => {
    page.url = '/tasks?panel=task-1';
    page.props = { detail: { id: 'task-1', title: 'Renew the lease', deleted_at: null } };
    render(<App />);
    fireEvent.click(button());
    const composer = await screen.findByRole('textbox');
    expect(screen.getByText(/Renew the lease/)).toBeTruthy();

    fireEvent.change(composer, { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer, { key: 'Enter' });
    await waitFor(() =>
        expect(screen.getByRole('link', { name: 'Open in full page' }).getAttribute('href')).toBe('/assistant/chat-1'),
    );
    const stored = request.mock.calls.find(([url, init]) => url.endsWith('/threads') && init?.method === 'POST');
    expect(JSON.parse(stored?.[1]?.body as string)).toEqual({
        context_entity_type: 'task',
        context_entity_id: 'task-1',
    });
});

test('ASST-B16: a record taken off the chat is not sent with the question', async () => {
    page.url = '/tasks?panel=task-1';
    page.props = { detail: { id: 'task-1', title: 'Renew the lease', deleted_at: null } };
    render(<App />);
    fireEvent.click(button());
    const composer = await screen.findByRole('textbox');
    fireEvent.click(screen.getByRole('button', { name: en.assistant.removeContext }));
    expect(screen.queryByText(/Renew the lease/)).toBeNull();

    fireEvent.change(composer, { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer, { key: 'Enter' });
    await waitFor(() => expect(request.mock.calls.some(([url]) => url.endsWith('/messages'))).toBe(true));
    const stored = request.mock.calls.find(([url, init]) => url.endsWith('/threads') && init?.method === 'POST');
    expect(JSON.parse(stored?.[1]?.body as string)).toEqual({});
});

test('ASST-B16: press and hold offers to hide it', async () => {
    render(<App />);
    fireEvent.contextMenu(button());
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Hide the button' }));
    expect(page.visit).toHaveBeenCalledWith(
        '/account/preferences',
        expect.objectContaining({ data: { key: 'user.assistant_button', value: 'hidden' } }),
    );
});

test('ASST-B16: the full page goes back to where the reader was, with the same chat open over it', async () => {
    page.url = '/tasks?view=today';
    const view = render(<App />);
    page.url = '/assistant/chat-1';
    view.rerender(<App />);
    fireEvent.click(screen.getByRole('button', { name: 'Minimize' }));
    expect(page.visit).toHaveBeenCalledWith('/tasks?view=today');

    page.url = '/tasks?view=today';
    view.rerender(<App />);
    expect(await screen.findByRole('dialog')).toBeTruthy();
    await waitFor(() =>
        expect(request.mock.calls.some(([url]) => url === '/api/v1/assistant/threads/chat-1')).toBe(true),
    );
});

test('ASST-B16: words not sent go along to the full page, and come back with the panel', async () => {
    const full = (
        <IntlProvider locale="en" messages={en} timeZone="UTC">
            <ToastHost label="Notices" closeLabel="Close">
                <FullPage />
            </ToastHost>
        </IntlProvider>
    );
    const panel = render(<App />);
    fireEvent.click(button());
    fireEvent.change(await screen.findByRole('textbox'), { target: { value: 'Half a question' } });
    panel.unmount();

    const opened = render(full);
    expect(screen.getByRole<HTMLTextAreaElement>('textbox').value).toBe('Half a question');
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Half a question more' } });
    opened.unmount();

    render(<App />);
    fireEvent.click(button());
    const composer = await screen.findByRole<HTMLTextAreaElement>('textbox');
    expect(composer.value).toBe('Half a question more');
    fireEvent.change(composer, { target: { value: '' } });
});

test('ASST-B16: a saved chat has its own unsent words when the panel comes back from the full page', async () => {
    const view = render(<App />);
    fireEvent.click(button());
    const composer = await screen.findByRole<HTMLTextAreaElement>('textbox');
    fireEvent.change(composer, { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer, { key: 'Enter' });
    await screen.findByRole('button', { name: 'Try again' });
    fireEvent.change(composer, { target: { value: 'And next week?' } });

    page.url = '/assistant/chat-1';
    view.rerender(<App />);
    expect(screen.queryByRole('textbox')).toBeNull();
    page.url = '/';
    view.rerender(<App />);
    fireEvent.click(button());

    const back = await screen.findByRole<HTMLTextAreaElement>('textbox');
    expect(back.value).toBe('And next week?');
    fireEvent.change(back, { target: { value: '' } });
});

test('ASST-B16: a question sent before its chat has loaded starts no new one, and keeps its words', async () => {
    const saved = '/api/v1/assistant/threads/chat-1';
    const view = render(<App />);
    page.url = '/assistant/chat-1';
    view.rerender(<App />);
    fireEvent.click(screen.getByRole('button', { name: 'Minimize' }));

    let arrive: (answer: Response) => void = () => {};
    let reads = 0;
    const usual = request.getMockImplementation();
    request.mockImplementation((url, init) => {
        if (url !== saved) return usual!(url, init);
        reads += 1;
        // The first read never reaches the server, the second finds it in trouble, and the third is held back.
        if (reads === 1) return Promise.reject(new TypeError('offline'));
        if (reads === 2) return answer({}, 502);
        return new Promise<Response>((resolve) => (arrive = resolve));
    });
    page.url = '/';
    view.rerender(<App />);
    const composer = await screen.findByRole<HTMLTextAreaElement>('textbox');
    await waitFor(() => expect(reads).toBe(1));
    await act(async () => {});

    fireEvent.click(screen.getByRole('button', { name: en.assistant.starterBriefing }));
    expect((await screen.findByRole('alert')).textContent).toContain(en.assistant.networkError);
    expect(composer.value).toBe(en.assistant.starterBriefing);

    fireEvent.change(composer, { target: { value: 'And next week?' } });
    fireEvent.keyDown(composer, { key: 'Enter' });
    fireEvent.keyDown(composer, { key: 'Enter' });
    await waitFor(() => expect(reads).toBe(3));
    expect(composer.value).toBe('And next week?');

    await act(async () => arrive(new Response(JSON.stringify({ thread: { ...summary, turns: [] } }))));
    expect(composer.value).toBe('And next week?');
    fireEvent.keyDown(composer, { key: 'Enter' });
    await waitFor(() => expect(request.mock.calls.some(([url]) => url === `${saved}/messages`)).toBe(true));
    expect(request.mock.calls.some(([url, init]) => url.endsWith('/threads') && init?.method === 'POST')).toBe(false);
});

/** A record's page with its menu, or the full page saying what it was opened to ask about. */
function Place({ leave = (then) => then() }: { leave?: (then: () => void) => void }) {
    const chat = useQuickChat();

    return page.url.startsWith('/assistant') ? (
        <p>About: {chat?.about?.title ?? 'nothing'}</p>
    ) : (
        <Menu>
            <MenuTrigger>More</MenuTrigger>
            <MenuContent>
                <AskAssistant leave={leave} />
            </MenuContent>
        </Menu>
    );
}
const place = (leave?: (then: () => void) => void) => (
    <IntlProvider locale="en" messages={en} timeZone="UTC">
        <ToastHost label="Notices" closeLabel="Close">
            <QuickChatProvider>
                <Place leave={leave} />
                <AssistantButton />
            </QuickChatProvider>
        </ToastHost>
    </IntlProvider>
);
const askFromMenu = async () => {
    fireEvent.click(screen.getByRole('button', { name: 'More' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Ask the Assistant' }));
};
const lease = { detail: { id: 'task-1', title: 'Renew the lease', deleted_at: null } };

test('ASST-B21: a record menu opens the chat about the record, and offers it again once taken off', async () => {
    page.url = '/tasks?panel=task-1';
    page.props = { ...lease, assistant_button: false };
    render(place());

    await askFromMenu();
    await screen.findByRole('textbox');
    fireEvent.click(await screen.findByRole('button', { name: en.assistant.removeContext }));
    expect(screen.queryByText(/Renew the lease/)).toBeNull();

    await askFromMenu();
    expect(await screen.findByText(/Renew the lease/)).toBeTruthy();
});

test('ASST-B21: on a phone the record goes along to the full page once its edits are saved, and not further', async () => {
    page.url = '/tasks?panel=task-1';
    page.props = lease;
    page.desktop = false;
    let saved = () => {};
    const leave = (then: () => void) => void (saved = then);
    const view = render(place(leave));

    await askFromMenu();
    expect(page.visit).not.toHaveBeenCalled();
    act(() => saved());
    expect(page.visit).toHaveBeenCalledWith('/assistant');

    page.url = '/assistant';
    view.rerender(place(leave));
    expect(screen.getByText('About: Renew the lease')).toBeTruthy();

    page.url = '/assistant/chat-9';
    view.rerender(place(leave));
    expect(screen.getByText('About: nothing')).toBeTruthy();
});

test('ASST-B21: the menu has no such entry with chat off or for a record in the trash', async () => {
    page.url = '/tasks?panel=task-1';
    page.props = { ...lease, assistant_chat_enabled: false };
    const view = render(place());
    fireEvent.click(screen.getByRole('button', { name: 'More' }));
    await screen.findByRole('menu');
    expect(screen.queryByRole('menuitem')).toBeNull();

    page.props = { detail: { ...lease.detail, deleted_at: '2026-12-30T00:00:00Z' } };
    view.rerender(place());
    expect(screen.queryByRole('menuitem')).toBeNull();
});
