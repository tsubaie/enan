import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import type { AssistantProposalView, TurnView } from '../types';
import { VoiceCall } from './VoiceCall';

type FakeChannel = { onmessage?: (event: { data: ArrayBuffer }) => void };

/** The browser's side of the connection, played by hand. */
class FakePeer {
    static last: FakePeer;
    connectionState = 'new';
    localDescription = { sdp: 'offer' };
    onconnectionstatechange: (() => void) | null = null;
    ontrack: ((event: { track: { enabled: boolean }; streams: object[] }) => void) | null = null;
    ondatachannel: ((event: { channel: FakeChannel }) => void) | null = null;
    remote: unknown = null;
    channel = {
        readyState: 'connecting',
        sent: [] as { type: string; call_id?: string; item?: { output?: string } }[],
        onopen: null as (() => void) | null,
        onmessage: null as ((event: { data: string }) => void) | null,
        send(data: string) {
            this.sent.push(JSON.parse(data) as { type: string });
        },
        close: vi.fn(),
    };
    constructor() {
        FakePeer.last = this;
    }
    addTrack() {}
    close() {}
    createDataChannel() {
        return this.channel;
    }
    createOffer() {
        return Promise.resolve({ sdp: 'offer' });
    }
    setLocalDescription() {
        return Promise.resolve();
    }
    setRemoteDescription(answer: unknown) {
        this.remote = answer;
        this.channel.readyState = 'open';
        this.channel.onopen?.();
        return Promise.resolve();
    }
}

const track = { enabled: true, stop: vi.fn() };
const getUserMedia = vi.fn<() => Promise<unknown>>();
const answers = vi.fn<(path: string, method: string, body: Record<string, unknown>) => Response>();
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const proposal = (id: string, kind = 'complete_task') =>
    ({
        id,
        turn_id: 'turn',
        thread_id: 'chat',
        kind,
        status: 'pending',
        position: 0,
        target: { entity_type: 'task', id: 'task', title: 'Send the report' },
        result: null,
        before_snapshot: {},
        payload: {},
        warnings: [],
        has_blocking_warning: false,
        error_code: null,
        applied_at: null,
        undone_at: null,
        discarded_at: null,
    }) as AssistantProposalView;
const turnWith = (proposals: AssistantProposalView[], call: TurnView['call'] = null): TurnView => ({
    id: 'turn',
    role: 'call_summary',
    content: '',
    status: 'completed',
    tool_activity: [],
    citations: [],
    proposals,
    call,
    created_at: '2026-12-30T10:00:00Z',
});

const on = { ended: vi.fn(), applied: vi.fn(), close: vi.fn(), applyAll: vi.fn() };

function Chat() {
    const [turns, setTurns] = useState<TurnView[]>([]);
    return (
        <VoiceCall
            dir="ltr"
            turns={turns}
            captions={true}
            onCaptions={() => {}}
            thread={() => Promise.resolve('chat')}
            onFound={(_, turn) => setTurns([turn])}
            onApplied={on.applied}
            onEnded={on.ended}
            onClose={on.close}
            today="2026-12-30"
            onApplyProposal={() => {}}
            onDiscardProposal={() => {}}
            onApplyAllProposals={on.applyAll}
            onOpenCitation={() => {}}
        />
    );
}

const say = (event: object) => act(() => FakePeer.last.channel.onmessage?.({ data: JSON.stringify(event) }));
const sent = (type: string) => FakePeer.last.channel.sent.filter((event) => event.type === type);
const calls = (method: string) => answers.mock.calls.filter(([, used]) => used === method);
const state = () => screen.getByRole('status').textContent;
const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));

/** The voice asks for a tool. */
const askFor = (name: string, args = '{}') =>
    say({
        type: 'response.done',
        response: {
            status: 'completed',
            output: [{ type: 'function_call', call_id: 'c1', name, arguments: args }],
            usage: {
                input_token_details: { text_tokens: 5, audio_tokens: 7, cached_tokens_details: { audio_tokens: 3 } },
                output_token_details: { text_tokens: 2, audio_tokens: 0 },
            },
        },
    });
const hear = (id: string, words: string) => {
    say({ type: 'input_audio_buffer.committed', item_id: id });
    say({ type: 'conversation.item.input_audio_transcription.completed', item_id: id, transcript: words });
};

async function connect() {
    const view = renderWithMessages(<Chat />);
    await waitFor(() => expect(state()).toBe('Listening…'));
    return view;
}

beforeEach(() => {
    vi.stubGlobal('RTCPeerConnection', FakePeer);
    vi.stubGlobal(
        'AudioContext',
        class {
            createAnalyser() {
                return { fftSize: 0, getFloatTimeDomainData: () => {} };
            }
            createMediaStreamSource() {
                return { connect: () => {} };
            }
            close() {
                return Promise.resolve();
            }
        },
    );
    vi.stubGlobal('Audio', class {});
    vi.stubGlobal(
        'fetch',
        vi.fn((path: string, init: { method: string; body: string }) =>
            Promise.resolve(answers(path, init.method, JSON.parse(init.body) as Record<string, unknown>)),
        ),
    );
    Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: { getUserMedia } });
    getUserMedia.mockResolvedValue({ getTracks: () => [track], getAudioTracks: () => [track] });
    track.enabled = true;
    answers.mockImplementation((path, method) => {
        if (method === 'DELETE') return json({ turn: turnWith([]), thread_title: 'Late tasks' });
        if (path.endsWith('/calls'))
            return json(
                {
                    call_id: 'call',
                    provider: 'openai',
                    answer: 'answer',
                    events: [{ type: 'conversation.item.create' }],
                },
                201,
            );
        return json({ call_id: 'call', provider: 'openai', answer: 'answer', events: [] });
    });
});
afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.clearAllMocks();
});

test('ASST-C07: a call connects, passes on what was said before, and is saved when it ends', async () => {
    await connect();
    expect(answers).toHaveBeenCalledWith('/api/v1/assistant/threads/chat/calls', 'POST', { offer: 'offer' });
    expect(FakePeer.last.remote).toEqual({ type: 'answer', sdp: 'answer' });
    expect(sent('conversation.item.create')).toHaveLength(1);

    // The words of the question arrive after the answer began, and still stand before it.
    say({ type: 'input_audio_buffer.committed', item_id: 'q' });
    expect(state()).toBe('Thinking…');
    say({ type: 'response.output_audio_transcript.delta', item_id: 'a', delta: 'Three' });
    say({ type: 'output_audio_buffer.started' });
    expect(state()).toBe('Speaking…');
    say({
        type: 'conversation.item.input_audio_transcription.completed',
        item_id: 'q',
        transcript: 'What is late?',
    });
    say({ type: 'response.output_audio_transcript.done', item_id: 'a', transcript: 'Three tasks.' });

    press('End');
    expect(state()).toBe('Saving the call…');
    await waitFor(() => expect(on.close).toHaveBeenCalled());
    expect(calls('DELETE')).toHaveLength(1);
    expect(calls('DELETE')[0][2]).toMatchObject({
        report: {
            lines: [
                { who: 'user', text: 'What is late?' },
                { who: 'assistant', text: 'Three tasks.' },
            ],
        },
    });
    expect(on.ended).toHaveBeenCalledWith('chat', expect.objectContaining({ thread_title: 'Late tasks' }));
    expect(track.stop).toHaveBeenCalled();
});

test('ASST-C03: a tap cuts the Assistant off, and mute closes the microphone', async () => {
    await connect();
    say({ type: 'response.created' });
    say({ type: 'output_audio_buffer.started' });
    press('Speak or tap to interrupt');
    expect(sent('response.cancel')).toHaveLength(1);
    expect(sent('output_audio_buffer.clear')).toHaveLength(1);
    expect(state()).toBe('Listening…');

    press('Mute');
    expect(track.enabled).toBe(false);
});

test('ASST-C08: a tool runs on the server, and the voice goes on with its answer', async () => {
    await connect();
    answers.mockImplementation(() => json({ output: 'two tasks', turn: turnWith([]), applied: null }));
    askFor('tasks_list', '{"view":"overdue"}');
    await waitFor(() => expect(sent('response.create')).toHaveLength(1));
    expect(answers).toHaveBeenLastCalledWith(
        '/api/v1/assistant/calls/call/tools',
        'POST',
        expect.objectContaining({ name: 'tasks_list', arguments: '{"view":"overdue"}' }),
    );
    expect(sent('conversation.item.create').at(-1)?.item?.output).toBe('two tasks');

    // One that asks while the voice is answering waits for its turn: a second answer beside the first is refused.
    askFor('tasks_list');
    say({ type: 'response.created' });
    await waitFor(() => expect(sent('conversation.item.create')).toHaveLength(3));
    expect(sent('response.create')).toHaveLength(1);
    say({ type: 'response.done', response: { status: 'cancelled' } });
    expect(sent('response.create')).toHaveLength(2);
});

test('ASST-C05: only what is said after the card appears counts as the yes', async () => {
    await connect();
    hear('q1', 'Yes, finish that task');
    answers.mockImplementation(() => json({ output: 'staged', turn: turnWith([proposal('p1')]), applied: null }));
    askFor('propose_complete_task');
    await waitFor(() => expect(screen.getByText('Say “Yes, apply it”, or tap Apply.')).toBeTruthy());

    const lastTool = () => answers.mock.calls.at(-1)?.[2];
    askFor('apply_proposal');
    await waitFor(() => expect(lastTool()).toMatchObject({ name: 'apply_proposal', said: '', shown: ['p1'] }));

    // The voice acts on the sound; its words come a moment later.
    say({ type: 'input_audio_buffer.committed', item_id: 'q2' });
    const applied = { ...proposal('p1'), status: 'applied' as const };
    answers.mockImplementation(() => json({ output: 'applied', turn: turnWith([applied]), applied }));
    askFor('apply_proposal');
    say({
        type: 'conversation.item.input_audio_transcription.completed',
        item_id: 'q2',
        transcript: 'Yes, apply it',
    });
    await waitFor(() => expect(lastTool()).toMatchObject({ said: 'Yes, apply it' }));
    await waitFor(() => expect(on.applied).toHaveBeenCalledWith(applied));
    expect(screen.queryByText('Say “Yes, apply it”, or tap Apply.')).toBeNull();
});

test('ASST-C05: a change kept for later is not applied with the ones on screen', async () => {
    await connect();
    const stage = async (ids: string[]) => {
        const turn = turnWith(ids.map((id) => proposal(id)));
        answers.mockImplementation(() => json({ output: 'staged', turn, applied: null }));
        const before = sent('response.create').length;
        askFor('propose_complete_task');
        await waitFor(() => expect(sent('response.create')).toHaveLength(before + 1));
    };
    await stage(['p1']);
    press('Review after call');
    expect(screen.queryByRole('button', { name: 'Review after call' })).toBeNull();

    await stage(['p1', 'p2', 'p3']);
    expect(screen.getByText('This change requires tap confirmation.')).toBeTruthy();
    press('Apply all');
    expect(on.applyAll).toHaveBeenCalledWith('turn', {}, ['p2', 'p3']);
});

test('ASST-C04: a call that cannot start says why, and the chat is a tap away', async () => {
    const refusals: [() => void, string][] = [
        [() => getUserMedia.mockRejectedValueOnce(new Error('denied')), 'Microphone access is unavailable'],
        [
            () => answers.mockImplementation(() => json({ code: 'assistant_budget_reached' }, 429)),
            'The monthly limit for calls has been reached',
        ],
        // Asked too often, which is not the monthly limit.
        [() => answers.mockImplementation(() => json({}, 429)), 'The call could not start'],
        [
            () => answers.mockImplementation(() => json({ code: 'assistant_disabled' }, 403)),
            'Voice calls are turned off',
        ],
        [() => answers.mockImplementation(() => json({ code: 'call_unreachable' }, 502)), 'The call could not start'],
    ];
    for (const [arrange, said] of refusals) {
        arrange();
        renderWithMessages(<Chat />);
        await waitFor(() => expect(screen.getByRole('alert').textContent).toContain(said));
        cleanup();
    }
    expect(calls('DELETE')).toHaveLength(0);
});

test('ASST-C09: the server stops a call at the limit, with what was used so far', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await connect();
    say({
        type: 'response.done',
        response: {
            status: 'completed',
            output: [],
            usage: {
                input_token_details: { text_tokens: 5, audio_tokens: 7, cached_tokens_details: { audio_tokens: 3 } },
                output_token_details: { audio_tokens: 9 },
            },
        },
    });
    answers.mockImplementation(() => json({ code: 'assistant_budget_reached' }, 429));
    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(calls('PATCH')[0][2]).toMatchObject({
        report: { usage: { text_in: 5, audio_in: 7, audio_cached: 3, text_out: 0, audio_out: 9 } },
    });
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('The monthly limit for calls'));
    expect(calls('DELETE')).toHaveLength(1);
});

test('ASST-C10: a lost connection joins the same call again, with what was said', async () => {
    await connect();
    hear('q', 'What is late?');
    const lost = FakePeer.last;
    act(() => {
        lost.connectionState = 'failed';
        lost.onconnectionstatechange?.();
    });
    expect(state()).toBe('Reconnecting…');
    await waitFor(() => expect(state()).toBe('Listening…'));
    expect(FakePeer.last).not.toBe(lost);
    const again = answers.mock.calls.find(([path]) => path.endsWith('/calls/call/connection'));
    expect(again?.[2]).toMatchObject({ report: { lines: [{ who: 'user', text: 'What is late?' }] } });
});

test('ASST-C10: a call out of sight is silent, and over after a minute', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await connect();
    const see = (hidden: boolean) => {
        vi.spyOn(document, 'hidden', 'get').mockReturnValue(hidden);
        act(() => void document.dispatchEvent(new Event('visibilitychange')));
    };
    see(true);
    expect(track.enabled).toBe(false);
    expect(calls('PATCH')).toHaveLength(1);
    see(false);
    expect(track.enabled).toBe(true);

    see(true);
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(calls('DELETE')).toHaveLength(1);
    expect(on.close).toHaveBeenCalled();
    see(false);
});

test('ASST-C10: leaving the page ends the call', async () => {
    const { unmount } = await connect();
    unmount();
    await waitFor(() => expect(calls('DELETE')).toHaveLength(1));
});

/** Calls Gemini, which talks on a channel of its own. */
async function joinGemini() {
    renderWithMessages(<Chat />);
    await waitFor(() => expect(FakePeer.last.remote).toEqual({ type: 'answer', sdp: 'answer' }));
    const theirs: FakeChannel = {};
    act(() => FakePeer.last.ondatachannel?.({ channel: theirs }));
    return (event_type: string, more: object = {}) =>
        act(() =>
            theirs.onmessage?.({
                data: new TextEncoder().encode(JSON.stringify({ event_type, ...more })).buffer,
            }),
        );
}

test('ASST-C07: Gemini holds a call, in its own words', async () => {
    answers.mockImplementation((path, method) => {
        if (method === 'DELETE') return json({ turn: turnWith([]), thread_title: '' });
        if (path.endsWith('/tools')) return json({ output: 'two tasks', turn: turnWith([]), applied: null });
        return json({ call_id: 'call', provider: 'gemini', answer: 'answer', events: [] }, 201);
    });
    const tell = await joinGemini();
    // Open, but not listening before it says so.
    expect(state()).toBe('Connecting…');
    tell('interaction.connected');
    expect(state()).toBe('Listening…');

    tell('interaction.status_update', { status: 'in_progress' });
    tell('output.transcript.start', { transcript_id: 't0', source: 'user' });
    expect(state()).toBe('Listening…');
    tell('output.transcript.delta', { transcript_id: 't0', text: 'What is late?', transcription_type: 'final' });
    tell('output.transcript.stop', { transcript_id: 't0' });
    expect(state()).toBe('Thinking…');

    tell('function_call', { call_id: 'c1', name: 'tasks_list', arguments: { view: 'overdue' } });
    await waitFor(() =>
        expect(FakePeer.last.channel.sent).toEqual([
            {
                event_type: 'function_result',
                call_id: 'c1',
                name: 'tasks_list',
                is_error: false,
                result: { output: 'two tasks' },
            },
        ]),
    );
    expect(answers).toHaveBeenLastCalledWith(
        '/api/v1/assistant/calls/call/tools',
        'POST',
        expect.objectContaining({ arguments: '{"view":"overdue"}' }),
    );

    tell('output.audio.start');
    expect(state()).toBe('Speaking…');
    tell('output.transcript.start', { transcript_id: 't1', source: 'model' });
    tell('output.transcript.delta', { transcript_id: 't1', text: 'Two ', transcription_type: 'final' });
    tell('output.transcript.delta', { transcript_id: 't1', text: 'tasks.', transcription_type: 'final' });
    tell('output.transcript.stop', { transcript_id: 't1' });
    tell('output.audio.stop');
    // It counts from the start by itself, so the newest count is the whole.
    for (const tokens of [50, 90])
        tell('interaction.status_update', {
            status: 'in_progress',
            usage: {
                total_thought_tokens: 10,
                input_tokens_by_modality: [
                    { modality: 'text', tokens: 400 },
                    { modality: 'audio', tokens: 30 },
                ],
                output_tokens_by_modality: [
                    { modality: 'audio', tokens },
                    { modality: 'text', tokens: 5 },
                ],
            },
        });
    tell('interaction.status_update', { status: 'idle' });
    expect(state()).toBe('Listening…');

    press('End');
    await waitFor(() => expect(calls('DELETE')).toHaveLength(1));
    expect(calls('DELETE')[0][2]).toMatchObject({
        report: {
            lines: [
                { who: 'user', text: 'What is late?' },
                { who: 'assistant', text: 'Two tasks.' },
            ],
            usage: { text_in: 400, audio_in: 30, text_out: 15, audio_out: 90 },
        },
    });
});

const joined = () => json({ call_id: 'call', provider: 'gemini', answer: 'answer', events: [] }, 201);

test('ASST-C07: tools asked for together run one after another', async () => {
    let first: (answer: Response) => void = () => {};
    vi.stubGlobal(
        'fetch',
        vi.fn((path: string, { method, body }: { method: string; body: string }) => {
            answers(path, method, JSON.parse(body) as Record<string, unknown>);
            if (!path.endsWith('/tools')) return Promise.resolve(joined());
            return body.includes('"c1"')
                ? new Promise<Response>((resolve) => (first = resolve))
                : Promise.resolve(json({ output: 'b', turn: turnWith([proposal('a'), proposal('b')]), applied: null }));
        }),
    );
    const tell = await joinGemini();
    tell('interaction.connected');
    tell('function_call', { call_id: 'c1', name: 'tasks_complete' });
    tell('function_call', { call_id: 'c2', name: 'tasks_complete' });
    const asked = () => answers.mock.calls.filter(([path]) => path.endsWith('/tools'));
    await waitFor(() => expect(asked()).toHaveLength(1));

    await act(async () => first(json({ output: 'a', turn: turnWith([proposal('a')]), applied: null })));
    await waitFor(() => expect(FakePeer.last.channel.sent.map((event) => event.call_id)).toEqual(['c1', 'c2']));
});

test('ASST-C07: Gemini, interrupted, is not heard until its answer and its sound are over', async () => {
    answers.mockImplementation(joined);
    const tell = await joinGemini();
    const voice = { enabled: true };
    act(() => FakePeer.last.ontrack?.({ track: voice, streams: [{}] }));
    tell('interaction.connected');
    const speak = () => {
        tell('interaction.status_update', { status: 'in_progress' });
        tell('output.audio.start');
        press('Speak or tap to interrupt');
        expect(voice.enabled).toBe(false);
    };

    speak();
    tell('interaction.status_update', { status: 'idle' });
    expect(voice.enabled).toBe(false);
    tell('output.audio.stop');
    expect(voice.enabled).toBe(true);

    speak();
    tell('output.transcript.start', { transcript_id: 't0', source: 'user' });
    expect(voice.enabled).toBe(true);
});

test('ASST-C10: an answer of Gemini cut off by leaving the page is not shown as spoken', async () => {
    answers.mockImplementation(joined);
    const tell = await joinGemini();
    const voice = { enabled: true };
    act(() => FakePeer.last.ontrack?.({ track: voice, streams: [{}] }));
    tell('interaction.connected');
    tell('interaction.status_update', { status: 'in_progress' });
    const hidden = vi.spyOn(document, 'hidden', 'get');
    for (const away of [true, false]) {
        hidden.mockReturnValue(away);
        act(() => void document.dispatchEvent(new Event('visibilitychange')));
    }
    hidden.mockRestore();

    tell('output.audio.start');
    expect(voice.enabled).toBe(false);
    expect(state()).toBe('Thinking…');
    tell('output.audio.stop');
    tell('interaction.status_update', { status: 'idle' });
    expect(voice.enabled).toBe(true);
    expect(state()).toBe('Listening…');
});
