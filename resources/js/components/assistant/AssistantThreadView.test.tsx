import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { IntlProvider } from 'use-intl';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import en from '../../../lang/en.json';
import { AssistantMarkdown } from './AssistantMarkdown';
import { AssistantThreadView } from './AssistantThreadView';
import { AssistantVisualCards } from './AssistantVisualCards';
import { detectTextDirection } from './direction';
import type { TurnView } from './types';

afterEach(cleanup);

test('ASST-B04: detects RTL for Arabic replies and LTR for English replies', () => {
    expect(detectTextDirection('لخص المهام المتأخرة في لجنة التحول الرقمي', 'ltr')).toBe('rtl');
    expect(detectTextDirection('Which tasks are overdue this week?', 'rtl')).toBe('ltr');
});

test('ASST-B06 & ASST-B07: renders collapsible tool activity pill without raw JSON and opens citation peek', () => {
    const onOpenCitation = vi.fn();
    const turns: TurnView[] = [
        {
            id: 't1',
            role: 'user',
            content: 'Summarize committee tasks',
            status: 'completed',
            tool_activity: [],
            citations: [],
            created_at: '2026-12-29T10:00:00Z',
        },
        {
            id: 't2',
            role: 'assistant',
            content: 'Found one overdue task in [[cite:committee:11111111-1111-1111-1111-111111111111]].',
            status: 'completed',
            tool_activity: [
                {
                    area: 'committees',
                    source_count: 1,
                    records: [
                        {
                            entity_type: 'committee',
                            id: '11111111-1111-1111-1111-111111111111',
                            title: 'Digital Transformation Committee',
                        },
                    ],
                },
            ],
            citations: [
                {
                    entity_type: 'committee',
                    id: '11111111-1111-1111-1111-111111111111',
                    title: 'Digital Transformation Committee',
                },
            ],
            created_at: '2026-12-29T10:00:02Z',
        },
    ];

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={turns}
            context={{ entity_type: 'committee', id: 'c1', title: 'Digital Transformation Committee' }}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onDismissContext={vi.fn()}
            onOpenCitation={onOpenCitation}
        />,
    );

    const pill = screen.getByRole('button', { name: /Searched committees/i });
    expect(pill.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByText(/entity_type/i)).toBeNull();

    fireEvent.click(pill);
    expect(pill.getAttribute('aria-expanded')).toBe('true');

    const chips = screen.getAllByRole('button', { name: 'Open Digital Transformation Committee' });
    fireEvent.click(chips[0]);
    expect(onOpenCitation).toHaveBeenCalledTimes(1);
});

test('ASST-B04: Stop button interrupts streaming and Retry button retries failed prompt', () => {
    const onStop = vi.fn();
    const onRetry = vi.fn();

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={[]}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={true}
            streamingText="Partial executive answer..."
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={onStop}
            onRetry={onRetry}
            onOpenCitation={vi.fn()}
        />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
    expect(onStop).toHaveBeenCalledTimes(1);

    cleanup();

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={[]}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage="Connection interrupted."
            canRetry={true}
            onSend={vi.fn()}
            onStop={onStop}
            onRetry={onRetry}
            onOpenCitation={vi.fn()}
        />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(onRetry).toHaveBeenCalledTimes(1);
});

test('ASST-B04 & ASST-B07: renders Markdown headings, bold, nested lists, rules, blockquotes, and inline citations', () => {
    const onOpenCitation = vi.fn();
    const turns: TurnView[] = [
        {
            id: 'm1',
            role: 'assistant',
            content: [
                '### مؤشرات متأخرة',
                '- **معدل دوران الموظفين** [[cite:kpi:11111111-1111-1111-1111-111111111111]]',
                '  - آخر قراءة: **9.5%**',
                '---',
                '> لا توجد مؤشرات متعثرة حالياً.',
            ].join('\n'),
            status: 'completed',
            tool_activity: [],
            citations: [
                {
                    entity_type: 'kpi',
                    id: '11111111-1111-1111-1111-111111111111',
                    title: 'معدل دوران الموظفين',
                },
            ],
            created_at: '2026-12-29T10:00:00Z',
        },
    ];

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="rtl"
            turns={turns}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={onOpenCitation}
        />,
    );

    expect(screen.getByRole('heading', { level: 3, name: 'مؤشرات متأخرة' })).toBeTruthy();
    expect(screen.queryByText(/###/)).toBeNull();
    expect(screen.queryByText(/\*\*/)).toBeNull();
    expect(screen.getByText('9.5%').tagName).toBe('STRONG');
    expect(screen.getByText('لا توجد مؤشرات متعثرة حالياً.').closest('blockquote')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Open معدل دوران الموظفين' }));
    expect(onOpenCitation).toHaveBeenCalledTimes(1);
});

test('ASST-B07: renders scannable visual KPI gauge cards inside assistant replies and opens peek on tap', () => {
    const onOpenCitation = vi.fn();
    const turns: TurnView[] = [
        {
            id: 'v1',
            role: 'assistant',
            content: 'One KPI has a stale reading and needs an update.',
            status: 'completed',
            tool_activity: [],
            citations: [],
            visuals: [
                {
                    kind: 'kpi',
                    id: 'kpi-1',
                    title: 'Employee Turnover',
                    status: 'stale',
                    achievement: 0.842,
                    now: null,
                },
            ],
            created_at: '2026-12-29T10:00:00Z',
        },
    ];

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={turns}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={onOpenCitation}
        />,
    );

    expect(screen.getByText('Employee Turnover')).toBeTruthy();
    expect(screen.getByText('84%')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open Employee Turnover' }).getAttribute('title')).toBe('Stale reading');

    fireEvent.click(screen.getByRole('button', { name: 'Open Employee Turnover' }));
    expect(onOpenCitation).toHaveBeenCalledTimes(1);
});

test('ASST-B04: aligns both user and assistant bubbles to inline-start with user and assistant avatars', () => {
    const turns: TurnView[] = [
        {
            id: 'u1',
            role: 'user',
            content: 'مرحباً',
            status: 'completed',
            tool_activity: [],
            citations: [],
            created_at: '2026-12-29T10:00:00Z',
        },
        {
            id: 'a1',
            role: 'assistant',
            content: 'أهلاً بك',
            status: 'completed',
            tool_activity: [],
            citations: [],
            created_at: '2026-12-29T10:00:01Z',
        },
    ];

    const { container } = renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="rtl"
            userName="Tariq Al-Subaie"
            turns={turns}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );

    const userRow = container.querySelector('[data-role="user"]');
    const assistantRow = container.querySelector('[data-role="assistant"]');
    expect(userRow?.className).toContain('justify-start');
    expect(assistantRow?.className).toContain('justify-start');
    expect(userRow?.textContent).toContain('TA');
    expect(assistantRow?.querySelector('svg')).toBeTruthy();
});

test('ASST-B08: renders temporary chat banner and empty state with exit action', () => {
    const onExitTemporary = vi.fn();

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={[]}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={vi.fn()}
            temporary={true}
            onExitTemporary={onExitTemporary}
        />,
    );

    expect(screen.getByText('Temporary chat — not saved and cleared automatically when you leave.')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Temporary chat' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Exit' }));
    expect(onExitTemporary).toHaveBeenCalledTimes(1);
});

test('ASST-B01: renders Archive and Delete actions in open thread header and triggers callbacks', async () => {
    const onToggleArchive = vi.fn();
    const onTrash = vi.fn();

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="rtl"
            turns={[]}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={vi.fn()}
            threadTitle="مراجعة الربع الرابع"
            isArchived={false}
            isTrashed={false}
            onToggleArchive={onToggleArchive}
            onTrash={onTrash}
        />,
    );

    expect(screen.getByRole('heading', { level: 2, name: 'مراجعة الربع الرابع' })).toBeTruthy();
    for (const name of ['Archive', 'Delete']) {
        fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
        fireEvent.click(await screen.findByRole('menuitem', { name }));
    }

    expect(onToggleArchive).toHaveBeenCalledTimes(1);
    expect(onTrash).toHaveBeenCalledTimes(1);
});

test('ASST-B10: a table centres its columns of short values and leaves names and sentences alone', () => {
    const turn: TurnView = {
        id: 'table',
        role: 'assistant',
        content: [
            '| Task | Due | Status |',
            '| --- | --- | --- |',
            '| Send the pack | 18 December | High |',
            '| Budget | 20 December | High, waiting on three people |',
        ].join('\n'),
        status: 'completed',
        tool_activity: [],
        citations: [],
        created_at: '2026-12-29T10:00:00Z',
    };

    renderWithMessages(
        <AssistantThreadView
            today="2026-12-29"
            dir="ltr"
            turns={[turn]}
            context={null}
            draft=""
            onDraftChange={vi.fn()}
            streaming={false}
            streamingText=""
            streamingSteps={[]}
            errorMessage={null}
            canRetry={false}
            onSend={vi.fn()}
            onStop={vi.fn()}
            onRetry={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );

    const centred = screen.getAllByRole('columnheader').map((header) => header.hasAttribute('data-short'));
    expect(centred).toEqual([false, true, false]);
    // On a narrow screen each value is read after its column's name.
    expect(screen.getByRole('cell', { name: '18 December' }).dataset.label).toBe('Due');
});

test('ASST-B07: a name written just before its own link is shown once', () => {
    const wajd = { entity_type: 'person', id: '0195c200-0000-7000-8000-000000000002', title: 'وجد العمار' };
    const cite = `[[cite:person:${wajd.id}]]`;

    const { container } = renderWithMessages(
        <AssistantMarkdown
            dir="rtl"
            content={`وجد العمار ${cite} ثم **وجد العمار** ${cite} ومهمة عند وجد العمار`}
            citations={[wajd]}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(container.textContent?.match(/وجد العمار/g)).toHaveLength(3);
});

test('ASST-B11: a card keeps its result, dates it, and says what the KPI reads now only when it moved', () => {
    const cards = [
        {
            kind: 'kpi',
            id: 'a',
            title: 'Moved',
            status: 'near_target',
            achievement: 0.88,
            now: { status: 'on_target', achievement: 1.02 },
        },
        { kind: 'kpi', id: 'b', title: 'Same', status: 'near_target', achievement: 0.97, now: null },
        {
            kind: 'kpi',
            id: 'c',
            title: 'Unmeasured',
            status: 'near_target',
            achievement: 0.93,
            now: { status: 'no_target', achievement: null },
        },
    ] as const;

    renderWithMessages(
        <AssistantVisualCards
            cards={[...cards]}
            note={{ kind: 'captured', day: '2026-12-29' }}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(screen.getByText('Results as of December 29, 2026')).toBeTruthy();
    expect(screen.getByText('88%')).toBeTruthy();
    expect(screen.getByText('Now 102%')).toBeTruthy();
    expect(screen.getByText('Now No target')).toBeTruthy();
    expect(screen.getAllByText(/^Now /)).toHaveLength(2);
});

test('ASST-B04: an answer is shown from its first line, and the question alone from the end', () => {
    const say = (id: string, role: 'user' | 'assistant'): TurnView => ({
        id,
        role,
        content: id,
        status: 'completed',
        tool_activity: [],
        citations: [],
        created_at: '2026-12-29T10:00:00Z',
    });
    const list = { current: null as HTMLDivElement | null };
    // The thread is 2000 px tall in a 500 px window, and its newest message starts at 900 px.
    vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(2000);
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(500);
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
        return new DOMRect(0, this.dataset.role ? 900 - (list.current?.scrollTop ?? 0) : 0, 0, 0);
    });
    const shown = (turns: TurnView[]) => (
        <IntlProvider locale="en" messages={en}>
            <AssistantThreadView
                today="2026-12-29"
                dir="ltr"
                turns={turns}
                context={null}
                draft=""
                onDraftChange={vi.fn()}
                streaming={false}
                streamingText=""
                streamingSteps={[]}
                errorMessage={null}
                canRetry={false}
                onSend={vi.fn()}
                onStop={vi.fn()}
                onRetry={vi.fn()}
                onOpenCitation={vi.fn()}
                scrollContainerRef={list}
            />
        </IntlProvider>
    );

    const view = render(shown([say('question', 'user')]));
    expect(list.current?.scrollTop).toBe(1500);
    view.rerender(shown([say('question', 'user'), say('answer', 'assistant')]));
    expect(list.current?.scrollTop).toBe(884);
    vi.restoreAllMocks();
});

test('ASST-C02, ASST-C06: a call starts where nothing is typed yet, and leaves its summary in the chat', () => {
    const onCall = vi.fn();
    const view = (draft: string, calls = true) => (
        <IntlProvider locale="en" messages={en} timeZone="UTC">
            <AssistantThreadView
                today="2026-12-29"
                dir="ltr"
                assistantName="Noura"
                turns={[
                    {
                        id: 'c1',
                        role: 'call_summary',
                        content: '',
                        status: 'completed',
                        tool_activity: [],
                        citations: [{ entity_type: 'committee', id: 'x', title: 'Digital Transformation Committee' }],
                        call: {
                            seconds: 134,
                            takeaways: ['The portal launch moved to February.'],
                            transcript: [
                                { who: 'user', text: 'What did the committee decide?' },
                                { who: 'assistant', text: 'It moved the launch.' },
                            ],
                        },
                        created_at: '2026-12-29T10:00:00Z',
                    },
                ]}
                context={null}
                draft={draft}
                onDraftChange={vi.fn()}
                streaming={false}
                streamingText=""
                streamingSteps={[]}
                errorMessage={null}
                canRetry={false}
                onSend={vi.fn()}
                onStop={vi.fn()}
                onRetry={vi.fn()}
                onOpenCitation={vi.fn()}
                onCall={calls ? onCall : undefined}
            />
        </IntlProvider>
    );
    const { rerender } = render(view(''));
    fireEvent.click(screen.getByRole('button', { name: 'Talk to the Assistant' }));
    expect(onCall).toHaveBeenCalled();

    expect(screen.getByRole('timer', { name: 'Call length' }).textContent).toBe('02:14');
    expect(screen.getByText('The portal launch moved to February.')).toBeTruthy();
    expect(screen.queryByText('It moved the launch.')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Show transcript' }));
    expect(screen.getByText('It moved the launch.')).toBeTruthy();
    expect(screen.getByText('Noura')).toBeTruthy();

    rerender(view('Hello'));
    expect(screen.queryByRole('button', { name: 'Talk to the Assistant' })).toBeNull();
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Send' }).disabled).toBe(false);
    rerender(view('', false));
    expect(screen.queryByRole('button', { name: 'Talk to the Assistant' })).toBeNull();
});
