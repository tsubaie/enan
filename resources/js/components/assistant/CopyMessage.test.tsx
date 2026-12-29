import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AssistantMarkdown } from './AssistantMarkdown';
import { CopyMessage } from './CopyMessage';
import type { TurnView } from './types';

const ID = '11111111-1111-1111-1111-111111111111';

const turn = (over: Partial<TurnView>): TurnView => ({
    id: 't1',
    role: 'user',
    content: 'What is late?',
    status: 'completed',
    tool_activity: [],
    citations: [],
    created_at: '2026-12-29T10:00:00Z',
    ...over,
});

const clipboard = (value: unknown) => Object.defineProperty(navigator, 'clipboard', { value, configurable: true });

const press = (name: string) =>
    act(async () => {
        fireEvent.click(screen.getByRole('button', { name }));
    });

afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
});

test('ASST-B15: a question is copied as it was written, and a refusal says so', async () => {
    const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();
    clipboard({ writeText });
    renderWithMessages(<CopyMessage turn={turn({})} />);

    await press('Copy question');
    expect(writeText).toHaveBeenCalledExactlyOnceWith('What is late?');
    expect(screen.getByRole('status').textContent).toBe('Copied');

    clipboard(undefined);
    await press('Copy question');
    expect(screen.getByRole('status').textContent).toMatch(/Copying failed/);
});

test('ASST-B15: an answer is copied with record names, its table as a table', async () => {
    const write = vi.fn<(items: { parts: Record<string, Blob> }[]) => Promise<void>>().mockResolvedValue();
    clipboard({ write });
    vi.stubGlobal(
        'ClipboardItem',
        class {
            constructor(public parts: Record<string, Blob>) {}
        },
    );
    const answer = turn({
        role: 'assistant',
        content: `| Item | Owner |\n| --- | --- |\n| [[cite:task:${ID}]] | You |`,
        citations: [{ entity_type: 'task', id: ID, title: 'Renew the lease' }],
    });
    renderWithMessages(
        <div data-role="assistant">
            <AssistantMarkdown
                content={answer.content}
                citations={answer.citations}
                dir="rtl"
                onOpenCitation={() => {}}
            />
            <CopyMessage turn={answer} />
        </div>,
    );

    await press('Copy answer');
    const { parts } = write.mock.calls[0][0][0];
    expect(await parts['text/plain'].text()).toBe('| Item | Owner |\n| --- | --- |\n| Renew the lease | You |');
    const html = await parts['text/html'].text();
    expect(html).toContain('Renew the lease</td>');
    expect(html).toContain('dir="rtl"');
    expect(html).not.toContain('<button');
});
