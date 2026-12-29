import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AssistantThreadView } from './AssistantThreadView';
import { detectTextDirection, splitInlineCitations } from './direction';
import type { TurnView } from './types';

afterEach(cleanup);

test('ASST-B04: detects RTL for Arabic replies and LTR for English replies', () => {
    expect(detectTextDirection('لخص المهام المتأخرة في لجنة التحول الرقمي', 'ltr')).toBe('rtl');
    expect(detectTextDirection('Which tasks are overdue this week?', 'rtl')).toBe('ltr');
});

test('ASST-B07: splits inline citation markers into verified chips and drops unknown tokens', () => {
    const segments = splitInlineCitations(
        'Checked [[cite:committee:11111111-1111-1111-1111-111111111111]] and [[cite:note:22222222-2222-2222-2222-222222222222]].',
        [
            {
                entity_type: 'committee',
                id: '11111111-1111-1111-1111-111111111111',
                title: 'Digital Transformation Committee',
            },
        ],
    );

    expect(segments).toHaveLength(3);
    expect(segments[1]).toMatchObject({
        kind: 'citation',
        citation: { title: 'Digital Transformation Committee' },
    });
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
                    category: 'HR',
                    unit: 'percent',
                    direction: 'lower',
                    status: 'stale',
                    value: 9.5,
                    current: 9.5,
                    current_date: '2024-12-20',
                    target: 8,
                    achievement: 0.842,
                    percent_change: -1.2,
                    owner: 'Sara',
                    trend: [11.0, 10.2, 9.5],
                },
            ],
            created_at: '2026-12-29T10:00:00Z',
        },
    ];

    renderWithMessages(
        <AssistantThreadView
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

test('ASST-B01: renders Archive and Delete actions in open thread header and triggers callbacks', () => {
    const onToggleArchive = vi.fn();
    const onTrash = vi.fn();

    renderWithMessages(
        <AssistantThreadView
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
    fireEvent.click(screen.getByRole('button', { name: 'Archive' }));
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));

    expect(onToggleArchive).toHaveBeenCalledTimes(1);
    expect(onTrash).toHaveBeenCalledTimes(1);
});
