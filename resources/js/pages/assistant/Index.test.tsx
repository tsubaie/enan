import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { IntlProvider } from 'use-intl';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import type { AssistantProposalView, ThreadDetail, TurnView } from '@/components/assistant/types';

import en from '../../../lang/en.json';
import AssistantIndex from './Index';

const inertia = vi.hoisted(() => ({
    desktop: true,
    reload: vi.fn(),
    navigated: undefined as ((event: { detail: { type: string } }) => void) | undefined,
}));

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: {
        visit: vi.fn(),
        reload: inertia.reload,
        on: (_: string, listener: typeof inertia.navigated) => {
            inertia.navigated = listener;
            return () => {};
        },
    },
    usePage: () => ({ url: '/assistant', props: { dir: 'ltr', assistant_avatar: 'classic', assistant_name: null } }),
}));
vi.mock('@/layouts/AppShell', () => ({
    AppShell: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    ShellTitle: () => null,
}));
vi.mock('@/entity/adapter/useBreakpoint', () => ({ useBreakpoint: () => inertia.desktop }));
const chat = vi.hoisted(() => ({ about: null as object | null, dropAbout: vi.fn() }));
vi.mock('@/layouts/quick-chat', async (original) => ({
    ...(await original<typeof import('@/layouts/quick-chat')>()),
    useQuickChat: () => ({ ...chat }),
}));
vi.mock('./AssistantRecordPanel', () => ({ AssistantRecordPanel: () => null }));

const request = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();

beforeEach(() => {
    request.mockReset();
    inertia.desktop = true;
    chat.about = null;
    chat.dropAbout.mockReset();
    inertia.reload.mockReset();
    window.history.replaceState(null, '', '/assistant');
    vi.stubGlobal('fetch', request);
});
afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
});

const at = '2026-12-29T10:00:00Z';

function turn(id: string, role: 'user' | 'assistant', content: string, proposals?: AssistantProposalView[]): TurnView {
    return { id, role, content, status: 'completed', tool_activity: [], citations: [], proposals, created_at: at };
}

function thread(id: string, turns: TurnView[]): ThreadDetail {
    return {
        id,
        title: `Chat ${id}`,
        context: null,
        to_review: false,
        archived_at: null,
        deleted_at: null,
        last_activity_at: at,
        created_at: at,
        turns,
    };
}

function page(active: ThreadDetail | null, threads: ThreadDetail[] = [], calls = false) {
    return (
        <IntlProvider locale="en" messages={en} timeZone="UTC">
            <ToastHost label="Notifications" closeLabel="Close">
                {/* Inertia builds the page anew for another chat. */}
                <AssistantIndex
                    key={active?.id}
                    chat_enabled={true}
                    calls={calls}
                    disabled_message={null}
                    threads={threads}
                    archived_threads={[]}
                    trashed_threads={[]}
                    active_thread={active}
                    detail={null}
                    detail_type={null}
                    detail_context={null}
                    today="2026-12-29"
                    user={{ name: 'Sara Ali', email: 'sara@example.com', can_administer: false }}
                />
            </ToastHost>
        </IntlProvider>
    );
}

const notices = () => screen.queryAllByText(/Could not reach the server/, { selector: '[data-slot="toast-title"]' });
const composer = () => screen.getByPlaceholderText<HTMLTextAreaElement>(/^Ask/);

type Frames = ReadableStreamDefaultController<Uint8Array>;

async function askThenLeave() {
    let stream!: Frames;
    request.mockResolvedValue(
        new Response(new ReadableStream<Uint8Array>({ start: (controller) => void (stream = controller) })),
    );
    const { rerender } = render(page(thread('a', [])));

    fireEvent.change(composer(), { target: { value: 'How are we doing?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    await waitFor(() => expect(request).toHaveBeenCalledTimes(1));
    rerender(page(thread('b', [])));

    return {
        comeBack: () => rerender(page(thread('a', [turn('u1', 'user', 'How are we doing?')]))),
        end: (event: string, payload: object) =>
            act(async () => {
                stream.enqueue(new TextEncoder().encode(`event: ${event}\ndata: ${JSON.stringify(payload)}\n\n`));
                stream.close();
                await new Promise((resolve) => setTimeout(resolve));
            }),
    };
}

const answer = { turn: turn('r1', 'assistant', 'Very well.') };

test('ASST-B04: coming back to a chat picks up the answer still being written', async () => {
    const reply = await askThenLeave();
    expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull();

    reply.comeBack();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeTruthy();
    fireEvent.change(composer(), { target: { value: 'Again?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    expect(request).toHaveBeenCalledTimes(1);

    await reply.end('done', answer);
    expect(screen.getAllByText('Very well.')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull();
});

test('ASST-B04: an answer that ended while its chat was closed is there on return', async () => {
    const reply = await askThenLeave();
    await reply.end('done', answer);
    expect(screen.queryByText('Very well.')).toBeNull();

    reply.comeBack();
    expect(screen.getAllByText('Very well.')).toHaveLength(1);
});

test('ASST-B04: an answer that failed while its chat was closed says so on return', async () => {
    const reply = await askThenLeave();
    await reply.end('error', { code: 'rate_limited', message: 'It failed.' });
    expect(screen.queryByText('It failed.')).toBeNull();

    reply.comeBack();
    expect(screen.getByText('It failed.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
});

test('ASST-B04: a second Enter before the first answer starts sends nothing', () => {
    request.mockReturnValue(new Promise(() => {}));
    render(page(null));

    fireEvent.change(composer(), { target: { value: 'Hello' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    fireEvent.keyDown(composer(), { key: 'Enter' });

    expect(request).toHaveBeenCalledTimes(1);
});

const card = (id: string, status: AssistantProposalView['status']): AssistantProposalView => ({
    id,
    turn_id: 'r1',
    thread_id: 'a',
    kind: 'create_task',
    status,
    position: 0,
    target: null,
    result: null,
    before_snapshot: {},
    payload: { title: `Task ${id}` },
    warnings: [],
    has_blocking_warning: false,
    error_code: null,
    applied_at: null,
    undone_at: null,
    discarded_at: null,
});

test('ASST-W07: Undo after Apply all leaves a card applied earlier alone', async () => {
    request.mockImplementation((url) =>
        Promise.resolve(
            Response.json(
                url.endsWith('/apply-all')
                    ? { proposals: ['early', 'one', 'two'].map((id) => card(id, 'applied')) }
                    : { proposal: card(url.split('/').at(-2) ?? '', 'undone') },
            ),
        ),
    );
    const cards = [card('early', 'applied'), card('one', 'pending'), card('two', 'pending')];
    render(page(thread('a', [turn('r1', 'assistant', 'Ready.', cards)])));

    fireEvent.click(screen.getByRole('button', { name: 'Apply all' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Undo' }));

    await waitFor(() => expect(request).toHaveBeenCalledTimes(3));
    expect(request.mock.calls.slice(1).map(([url]) => url)).toEqual([
        '/api/v1/assistant/proposals/two/undo',
        '/api/v1/assistant/proposals/one/undo',
    ]);
    // Read again from the server, so it shows even when another chat was opened since.
    await waitFor(() => expect(inertia.reload).toHaveBeenCalledTimes(1));
});

test('ASST-W02: a card says so when the server cannot be reached', async () => {
    request.mockRejectedValue(new TypeError('Failed to fetch'));
    render(page(thread('a', [turn('r1', 'assistant', 'Ready.', [card('one', 'pending')])])));

    for (const [index, name] of ['Apply', 'Discard'].entries()) {
        fireEvent.click(screen.getByRole('button', { name }));
        await waitFor(() => expect(notices()).toHaveLength(index + 1));
        await waitFor(() => expect(screen.getByRole<HTMLButtonElement>('button', { name }).disabled).toBe(false));
    }
});

test('ASST-B04: trying again keeps one copy of the question', async () => {
    request.mockImplementation(() => Promise.resolve(Response.json({ message: 'It failed.' }, { status: 500 })));
    render(page(thread('a', [])));

    fireEvent.change(composer(), { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('button', { name: 'Try again' }));

    await waitFor(() => expect(request).toHaveBeenCalledTimes(2));
    await screen.findByRole('button', { name: 'Try again' });
    expect(screen.getAllByText('What is late?')).toHaveLength(1);
});

test('ASST-B04: going back reads the chat again', () => {
    const { rerender } = render(page(thread('a', [])));

    inertia.navigated?.({ detail: { type: 'visit' } });
    expect(inertia.reload).not.toHaveBeenCalled();
    inertia.navigated?.({ detail: { type: 'history' } });
    expect(inertia.reload).toHaveBeenCalledTimes(1);

    rerender(page(thread('a', [turn('r1', 'assistant', 'Very well.')])));
    expect(screen.getByText('Very well.')).toBeTruthy();
});

test('ASST-B09: a chat that could not be moved to the trash stays, and the reader is told', async () => {
    request.mockRejectedValue(new TypeError('Failed to fetch'));
    render(page(thread('a', [turn('r1', 'assistant', 'Very well.')])));

    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Delete' }));

    await waitFor(() => expect(notices()).toHaveLength(1));
    expect(screen.getByText('Very well.')).toBeTruthy();
});

test.each(['Archive', 'Delete'])('ASST-B01: Undo after %s brings the chat back where it was', async (action) => {
    // The server sends what the page opened with, so Inertia passes on nothing new.
    inertia.reload.mockImplementation(({ onSuccess }: { onSuccess: () => void }) => onSuccess());
    request.mockImplementation(() => Promise.resolve(Response.json({ archived_at: at, deleted_at: at })));
    const open = thread('a', [turn('r1', 'assistant', 'Very well.')]);
    render(page(open, [thread('b', []), open]));
    const listed = () =>
        [...document.querySelectorAll('a[href^="/assistant/"]')].map((link) => link.getAttribute('href'));
    expect(listed()).toEqual(['/assistant/b', '/assistant/a']);

    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: action }));
    fireEvent.click(await screen.findByRole('button', { name: 'Undo' }));

    await waitFor(() => expect(listed()).toEqual(['/assistant/b', '/assistant/a']));
    expect(screen.getByText('Very well.')).toBeTruthy();
    expect(request).toHaveBeenCalledTimes(2);
});

test('ASST-B04: starting a new conversation lets a saved chat finish its answer', async () => {
    let signal: AbortSignal | null | undefined;
    request.mockImplementation((_, init) => {
        signal = init?.signal;
        return Promise.resolve(new Response(new ReadableStream<Uint8Array>()));
    });
    render(page(thread('a', [])));
    fireEvent.change(composer(), { target: { value: 'How are we doing?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    await waitFor(() => expect(request).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getAllByRole('button', { name: 'New conversation' })[0]);
    expect(signal?.aborted).toBe(false);
});

test('ASST-B08: a long temporary answer is cut to what the server takes back', async () => {
    // An emoji is two units long, and this one lies across the cut.
    const long = `${'x'.repeat(7999)}😀${'x'.repeat(999)}`;
    const frames = [
        `event: text_delta\ndata: ${JSON.stringify({ text: long })}\n\n`,
        `event: done\ndata: ${JSON.stringify({ turn: turn('t1', 'assistant', long) })}\n\n`,
    ];
    request.mockImplementation(() => Promise.resolve(new Response(frames.join(''))));
    render(page(null));
    fireEvent.click(screen.getAllByRole('button', { name: 'Temporary chat' })[0]);
    for (const question of ['First', 'Second']) {
        const asked = request.mock.calls.length;
        fireEvent.change(composer(), { target: { value: question } });
        fireEvent.keyDown(composer(), { key: 'Enter' });
        await waitFor(() => expect(request).toHaveBeenCalledTimes(asked + 1));
        await waitFor(() => expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull());
    }

    const sent = JSON.parse(request.mock.calls[1][1]?.body as string) as { history: { content: string }[] };
    expect(sent.history.map((item) => item.content.length)).toEqual([5, 7999]);
});

test('ASST-B20: on a phone a new chat greets the reader, offers what to ask, and does not zoom when typed in', async () => {
    inertia.desktop = false;
    request.mockImplementation((url) =>
        url.endsWith('/threads')
            ? Promise.resolve(Response.json({ thread: thread('a', []) }))
            : new Promise<Response>(() => {}),
    );
    render(page(null));

    expect(screen.getByText('How can I help today?')).toBeTruthy();
    expect(composer().className).toContain('pointer-coarse:text-base');
    fireEvent.click(screen.getAllByRole('button', { name: 'Summarize overdue tasks' })[0]);
    await waitFor(() => expect(request.mock.calls.at(-1)?.[0]).toMatch(/\/messages$/));
    expect(request.mock.calls.at(-1)?.[1]?.body).toContain('Summarize overdue tasks');
});

test('ASST-B20: a phone renames, archives and deletes the chat from its title', async () => {
    inertia.desktop = false;
    request.mockImplementation(() => Promise.resolve(Response.json({ archived_at: at, deleted_at: at })));
    render(page(thread('a', [turn('r1', 'assistant', 'Very well.')])));
    const choose = async (title: string, action: string) => {
        fireEvent.click(screen.getByRole('button', { name: `Options for ${title}` }));
        fireEvent.click(await screen.findByRole('menuitem', { name: action }));
    };

    await choose('Chat a', 'Rename');
    fireEvent.change(await screen.findByLabelText('Conversation title'), { target: { value: 'Budget' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
    await screen.findByRole('button', { name: 'Options for Budget' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Rename' })).toBeNull());

    await choose('Budget', 'Archive');
    await waitFor(() => expect(screen.getAllByText('Archived', { selector: 'header span' }).length).toBeGreaterThan(0));

    await choose('Budget', 'Move to trash');
    await waitFor(() => expect(screen.queryByText('Very well.')).toBeNull());
    expect(request.mock.calls.map(([url, init]) => `${init?.method} ${url}`)).toEqual([
        'PATCH /api/v1/assistant/threads/a',
        'POST /api/v1/assistant/threads/a/archive',
        'DELETE /api/v1/assistant/threads/a',
    ]);
});

test('ASST-B20: words not sent are there on return, for the chat they were typed in', () => {
    const draft = (value: string) => fireEvent.change(composer(), { target: { value } });
    const first = render(page(thread('kept', [])));
    draft('Half a ques');
    first.unmount();

    const other = render(page(thread('other', [])));
    expect(composer().value).toBe('');
    other.unmount();

    render(page(thread('kept', [])));
    expect(composer().value).toBe('Half a ques');
    draft('');
});

test('ASST-B09: a chat with an action to review says so until it is decided', async () => {
    request.mockImplementation(() => Promise.resolve(Response.json({ proposal: card('one', 'discarded') })));
    const open = thread('a', [turn('r1', 'assistant', 'Ready.', [card('one', 'pending')])]);
    render(page(open, [open, { ...thread('b', []), to_review: true }]));
    expect(screen.getAllByText('To review')).toHaveLength(2);

    fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(screen.getAllByText('To review')).toHaveLength(1));
});

test('ASST-B20: a new conversation starts empty, and leaves the words of the chat before it where they were', () => {
    const saved = thread('busy', []);
    const { unmount } = render(page(saved));
    fireEvent.change(composer(), { target: { value: 'Half a question' } });
    fireEvent.click(screen.getAllByRole('button', { name: 'New conversation' })[0]);
    expect(composer().value).toBe('');
    unmount();

    render(page(saved));
    expect(composer().value).toBe('Half a question');
    fireEvent.change(composer(), { target: { value: '' } });
});

test('ASST-C02: the call button is there for a member who can call, and the call leaves its card in the chat', async () => {
    const start = () => screen.queryByRole('button', { name: en.assistant.callStart });
    const { rerender } = render(page(thread('called', [])));
    expect(start()).toBeNull();

    // The microphone is refused, which is as far as a call gets here: the rest is VoiceCall's own test.
    Object.defineProperty(navigator, 'mediaDevices', {
        configurable: true,
        value: { getUserMedia: () => Promise.reject(new Error('denied')) },
    });
    vi.stubGlobal('Audio', class {});
    rerender(page(thread('called', []), [], true));
    fireEvent.click(start()!);
    expect((await screen.findByRole('alert')).textContent).toContain('Microphone access is unavailable');
    expect(screen.queryByPlaceholderText(/^Ask/)).toBeNull();
    cleanup();

    const call: TurnView = { ...turn('c1', 'user', ''), role: 'call_summary' };
    render(page(thread('called', [call]), [], true));
    // Cut off a moment ago: it has no card yet.
    expect(screen.queryByText('Voice call')).toBeNull();
    cleanup();
    const summary = { seconds: 134, takeaways: ['Book the hall'], transcript: [] };
    render(page(thread('called', [{ ...call, call: summary }]), [], true));
    expect(screen.getByText('Book the hall')).toBeTruthy();
});

test('ASST-B21: the full page a record menu opened keeps the record with the first question, unless it is taken off', async () => {
    inertia.desktop = false;
    chat.about = { entity_type: 'task', id: 'task-1', title: 'Renew the lease' };
    request.mockImplementation(async () => new Response('{}', { status: 500 }));
    const view = render(page(null));
    expect(screen.getByText(/Renew the lease/)).toBeTruthy();

    fireEvent.change(composer(), { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });
    await waitFor(() => expect(request).toHaveBeenCalled());
    expect(JSON.parse(request.mock.calls[0]?.[1]?.body as string)).toEqual({
        context_entity_type: 'task',
        context_entity_id: 'task-1',
    });

    fireEvent.click(screen.getByRole('button', { name: en.assistant.removeContext }));
    expect(chat.dropAbout).toHaveBeenCalled();
    chat.about = null;
    view.rerender(page(null));
    expect(screen.queryByText(/Renew the lease/)).toBeNull();
});

test('ASST-B21: once the chat is made it keeps the record, so the next new chat is not about it', async () => {
    chat.about = { entity_type: 'task', id: 'task-1', title: 'Renew the lease' };
    request.mockResolvedValueOnce(Response.json({ thread: thread('new', []) }));
    request.mockResolvedValue(new Response('{}', { status: 500 }));
    render(page(null));

    fireEvent.change(composer(), { target: { value: 'What is late?' } });
    fireEvent.keyDown(composer(), { key: 'Enter' });

    await waitFor(() => expect(chat.dropAbout).toHaveBeenCalled());
});
