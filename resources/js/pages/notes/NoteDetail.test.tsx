import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

let pageProps: Record<string, unknown> = {};

vi.mock('@inertiajs/react', async () => ({
    Form: (await import('@/testing/inertia')).Form,
    Link: ({ href, children, ...rest }: { href: string; children?: React.ReactNode }) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
    router: { reload: vi.fn() },
    usePage: () => ({ props: pageProps }),
}));

vi.mock('@/entity/adapter/useAction', () => ({
    SaveError: class SaveError extends Error {
        fields: Record<string, string> = {};
    },
    useAction: () => vi.fn().mockResolvedValue(undefined),
}));

vi.mock('@/entity/adapter/useFocus', () => ({
    useFocus: () => [false, vi.fn()] as const,
}));

import { NoteDetail } from './NoteDetail';
import type { NoteRecord } from './types';

afterEach(() => {
    pageProps = {};
    vi.restoreAllMocks();
    vi.useRealTimers();
    cleanup();
});

globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

const note: NoteRecord = {
    id: '0195c1f0-0000-7000-8000-00000000000a',
    revision: 1,
    title: 'Shared meeting',
    note_type: 'board_meeting',
    note_date: '2026-12-04',
    band: 'week',
    tags: ['board'],
    archived_at: null,
    open_tasks: 0,
    done_tasks: 0,
    content: 'Initial body @Noura',
    content_html: '<p>Initial body @Noura</p>',
    participants: [],
    tasks: [],
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-02T09:30:00Z',
    deleted_at: null,
    deleted_op_id: null,
    activity: [],
    can_edit: false,
    can_delete: false,
};

describe('NoteDetail', () => {
    it('ACCESS-B06 ACCESS-I07: a mentioned participant sees read-only metadata but can still edit content', () => {
        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <NoteDetail
                    note={note}
                    today="2026-12-05"
                    tags={['board']}
                    people={[]}
                    committees={[]}
                    api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
                />
            </ToastHost>,
        );

        expect(screen.getByRole('heading', { level: 2, name: 'Shared meeting' })).toBeTruthy();
        expect(screen.queryByRole('textbox', { name: 'Title' })).toBeNull();
        expect(screen.getByRole<HTMLFieldSetElement>('group').disabled).toBe(true);
        // Content editor sits outside the disabled metadata fieldset and opens on click.
        fireEvent.click(screen.getByText('Initial body @Noura'));
        const content = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Content' });
        expect(content.disabled).toBe(false);
        expect(content.readOnly).toBe(false);
        // AI-B01: Improve menu stays hidden while ai_enabled is false.
        expect(screen.queryByRole('button', { name: 'Improve with AI' })).toBeNull();
    });

    it('AI-B01 AI-B05: shows Improve with AI when ai_enabled is true and flushes unsaved typing before starting', () => {
        pageProps = { ai_enabled: true };
        const save = vi.fn();
        const settled = vi.fn();

        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <NoteDetail
                    note={{ ...note, can_edit: true }}
                    today="2026-12-05"
                    tags={['board']}
                    people={[]}
                    committees={[]}
                    api={{ save, errors: {}, close: () => {}, settled, revision: () => 2 }}
                />
            </ToastHost>,
        );

        // Type locally within the 5-second NOTES-B24 autosave window.
        fireEvent.click(screen.getByText('Initial body @Noura'));
        const content = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Content' });
        fireEvent.change(content, { target: { value: 'Initial body @Noura\n- Unsaved bullet' } });

        // Open Improve menu and trigger Format as meeting minutes.
        fireEvent.click(screen.getByRole('button', { name: 'Improve with AI' }));
        fireEvent.click(screen.getByRole('menuitem', { name: 'Format as meeting minutes' }));

        expect(save).toHaveBeenCalledWith({ content: 'Initial body @Noura\n- Unsaved bullet' });
        expect(settled).toHaveBeenCalledTimes(1);
    });

    it('AI-B05 AI-B06: keeps stale guard after failed regenerate and gates Apply while edit preview is pending', async () => {
        pageProps = { ai_enabled: true };
        const encoder = new TextEncoder();
        const sseFinished = (output: string, html: string) =>
            new Response(
                new ReadableStream({
                    start(controller) {
                        const frame = `event: finished\ndata: ${JSON.stringify({
                            output,
                            output_html: html,
                            revision: 1,
                            participants: {
                                replace: { added: [], removed: [], can_change_participants: true },
                                append: { added: [], removed: [], can_change_participants: true },
                            },
                        })}\n\n`;
                        controller.enqueue(encoder.encode(frame));
                        controller.close();
                    },
                }),
                { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
            );

        let currentRevision = 1;
        const fetchMock = vi
            .spyOn(globalThis, 'fetch')
            // Initial GET /notes/{note}/ai/proposals check for saved proposals on mount.
            .mockResolvedValueOnce(
                new Response(JSON.stringify(null), {
                    status: 200,
                    headers: { 'Content-Type': 'application/json' },
                }),
            )
            .mockResolvedValueOnce(sseFinished('## Improved V1', '<h2>Improved V1</h2>'))
            .mockResolvedValueOnce(
                new Response(JSON.stringify({ errors: { ai: 'rate_limited' } }), {
                    status: 422,
                    headers: { 'Content-Type': 'application/json' },
                }),
            )
            .mockResolvedValueOnce(
                new Response(
                    JSON.stringify({
                        added: [{ id: 'p2', full_name: 'Sara' }],
                        removed: [],
                        can_change_participants: true,
                        content_html: '<p>Edited with @Sara</p>',
                    }),
                    { status: 200, headers: { 'Content-Type': 'application/json' } },
                ),
            );

        const api = {
            save: () => {},
            errors: {},
            close: () => {},
            settled: (run: () => void) => run(),
            revision: () => currentRevision,
        };

        let setCurrentNote!: (next: NoteRecord) => void;
        function Harness() {
            const [current, setCurrent] = useState<NoteRecord>({ ...note, can_edit: true, revision: 1 });
            setCurrentNote = setCurrent;
            return (
                <ToastHost label="Notices" closeLabel="Close">
                    <NoteDetail
                        note={current}
                        today="2026-12-05"
                        tags={['board']}
                        people={[]}
                        committees={[]}
                        api={api}
                    />
                </ToastHost>
            );
        }

        renderWithMessages(<Harness />);

        fireEvent.click(screen.getByRole('button', { name: 'Improve with AI' }));
        fireEvent.click(screen.getByRole('menuitem', { name: 'Format as meeting minutes' }));

        await waitFor(() => {
            expect(screen.getByRole('heading', { level: 2, name: 'Improved V1' })).toBeTruthy();
        });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(false);

        // Note advances to revision 2 while the preview is open -> preview becomes stale.
        currentRevision = 2;
        act(() => {
            setCurrentNote({ ...note, can_edit: true, revision: 2, content: 'Updated V2' });
        });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);

        // Regenerating from latest fails -> old draft stays visible, AND stale stays true so V2 cannot be overwritten.
        fireEvent.click(screen.getByRole('button', { name: 'Regenerate from latest' }));
        await waitFor(() => {
            expect(screen.getByText(/rate limit/i)).toBeTruthy();
        });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
        expect(screen.getByText(/The note changed since this preview started/i)).toBeTruthy();

        // Bring note revision back to 1 to verify editing immediately disables Apply during the 300ms debounce,
        // and switching Replace/Append after editing fires only one preview check.
        currentRevision = 1;
        act(() => {
            setCurrentNote({ ...note, can_edit: true, revision: 1 });
        });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(false);

        vi.useFakeTimers();
        fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
        const editor = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Proposed' });
        fireEvent.change(editor, { target: { value: 'Edited with @Sara' } });
        // Immediately blocked before the 300ms debounce fires.
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);

        // Switching mode during the debounce resets the single timer instead of firing twice.
        fireEvent.click(screen.getByRole('radio', { name: 'Append' }));
        await act(async () => {
            await vi.advanceTimersByTimeAsync(350);
        });
        expect(fetchMock).toHaveBeenCalledTimes(4);
        expect(screen.getByText('Sara')).toBeTruthy();
    });

    it('AI-B06: hides Extract tasks & decisions and Suggest tags for content-only participants', () => {
        pageProps = { ai_enabled: true };

        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <NoteDetail
                    note={{ ...note, can_edit: false }}
                    today="2026-12-05"
                    tags={['board']}
                    people={[]}
                    committees={[]}
                    api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
                />
            </ToastHost>,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Improve with AI' }));
        expect(screen.getByRole('menuitem', { name: 'Clean up writing' })).toBeTruthy();
        expect(screen.queryByRole('menuitem', { name: 'Extract tasks & decisions' })).toBeNull();
        expect(screen.queryByRole('menuitem', { name: 'Suggest tags' })).toBeNull();
    });
});
