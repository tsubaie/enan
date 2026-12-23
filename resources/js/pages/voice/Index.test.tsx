import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import type { VoiceCaptureView } from '@/lib/voice-upload-client';
import { renderWithMessages } from '@/testing/render';

import VoiceInbox from './Index';

const reload = vi.hoisted(() => vi.fn());
const visit = vi.hoisted(() => vi.fn());
const commitVoiceProposals = vi.hoisted(() => vi.fn());
const redraftVoiceCapture = vi.hoisted(() => vi.fn());
const deleteVoiceCapture = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit, reload },
    usePage: () => ({ url: '/voice', props: { ai_enabled: true }, flash: {} }),
    usePoll: () => {},
}));

vi.mock('@/layouts/AppShell', () => ({
    AppShell: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    ShellTitle: ({ children, after }: { children: ReactNode; after?: ReactNode }) => (
        <div>
            <h1>{children}</h1>
            {after}
        </div>
    ),
    useShellPoll: () => {},
}));

vi.mock('@/layouts/voice-capture', () => ({
    useVoiceCapture: () => ({ enabled: true, open: vi.fn(), close: vi.fn() }),
}));

vi.mock('@/lib/voice-upload-client', async () => {
    const actual = await vi.importActual<typeof import('@/lib/voice-upload-client')>('@/lib/voice-upload-client');
    return {
        ...actual,
        commitVoiceProposals,
        redraftVoiceCapture,
        deleteVoiceCapture,
    };
});

beforeEach(() => {
    reload.mockReset();
    visit.mockReset();
    commitVoiceProposals.mockReset();
    redraftVoiceCapture.mockReset();
    deleteVoiceCapture.mockReset();
});
afterEach(cleanup);

const sampleCapture: VoiceCaptureView = {
    id: 'cap-1',
    mode: 'auto',
    status: 'ready',
    duration_seconds: 45,
    captured_at: '2026-12-23T10:00:00Z',
    captured_at_uncertain: false,
    has_audio: true,
    transcript: 'Board briefing with Nora and follow-up for Ali.',
    segments: [
        { speaker: null, start_seconds: 0, end_seconds: 5, text: 'Board briefing with Nora and follow-up for Ali.' },
    ],
    error_code: null,
    transcribed_at: '2026-12-23T10:01:00Z',
    audio_expires_at: '2026-12-30T10:00:00Z',
    transcript_expires_at: '2026-12-30T10:00:00Z',
    review_completed_at: null,
    created_at: '2026-12-23T10:00:00Z',
    proposals: [
        {
            id: 'prop-note',
            run_id: 'run-1',
            generation: 1,
            kind: 'create_note',
            status: 'pending',
            position: 0,
            depends_on_id: null,
            payload: {
                title: 'Board Briefing Note',
                content: 'Summary of discussion.',
                note_date: '2026-12-23',
                tags: ['Board'],
            },
            source_quote: 'Board briefing with Nora',
            warnings: [],
            default_selected: true,
            result_entity_type: null,
            result_entity_id: null,
        },
        {
            id: 'prop-task',
            run_id: 'run-1',
            generation: 1,
            kind: 'create_task',
            status: 'pending',
            position: 1,
            depends_on_id: 'prop-note',
            payload: {
                title: 'Send deck to Nora',
                due_date: '2026-12-25',
            },
            source_quote: 'Board briefing with Nora',
            warnings: [],
            default_selected: true,
            result_entity_type: null,
            result_entity_id: null,
        },
        {
            id: 'prop-ambiguous',
            run_id: 'run-1',
            generation: 1,
            kind: 'create_task',
            status: 'pending',
            position: 2,
            depends_on_id: null,
            payload: {
                title: 'Follow up with Ali',
            },
            source_quote: 'follow-up for Ali',
            warnings: [{ code: 'unclear_date' }],
            default_selected: false,
            result_entity_type: null,
            result_entity_id: null,
        },
    ],
};

describe('VoiceInbox (VOICE-B09)', () => {
    it('prompts explicitly for orphaned child task when parent note is unselected, and supports edit & re-draft', async () => {
        commitVoiceProposals.mockResolvedValue({
            committed: [{ proposal_id: 'prop-task', kind: 'create_task', entity_type: 'task', entity_id: 't-1' }],
            note_revisions: {},
        });
        redraftVoiceCapture.mockResolvedValue({ ...sampleCapture, status: 'transcribed' });

        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <VoiceInbox
                    captures={[sampleCapture]}
                    people={[{ id: 'p-1', full_name: 'Nora Salem' }]}
                    committees={[{ id: 'c-1', name: 'Board Committee' }]}
                    tags={['Board', 'Finance']}
                    today="2026-12-23"
                    selected="cap-1"
                />
            </ToastHost>,
        );

        // Two ready proposals are selected by default; the third ambiguous task stays unselected.
        expect(screen.getByRole('button', { name: 'Create 2 items' })).toBeTruthy();

        // Unselect the parent note while keeping its linked child task selected.
        fireEvent.click(screen.getAllByRole('button', { name: 'Board Briefing Note' })[0]);
        fireEvent.click(screen.getByRole('button', { name: 'Create 1 item' }));

        // Must NOT silently publish the parent note — shows explicit orphan-child prompt.
        expect(commitVoiceProposals).not.toHaveBeenCalled();
        expect(screen.getByText(/linked to an unselected note/i)).toBeTruthy();

        // Confirm creating the task unlinked passes unlinkOrphanedChildren = true.
        fireEvent.click(screen.getByRole('button', { name: 'Create unlinked' }));
        await waitFor(() => {
            expect(commitVoiceProposals).toHaveBeenCalledWith(
                'run-1',
                [expect.objectContaining({ id: 'prop-task' })],
                true,
            );
        });

        // Edit & re-draft submits edited transcript directly to /voice/captures/{id}/plans.
        fireEvent.click(screen.getByRole('button', { name: 'Edit & re-draft' }));
        const editor = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Private transcript' });
        fireEvent.change(editor, { target: { value: 'Updated transcript for Friday.' } });
        fireEvent.click(screen.getByRole('button', { name: 'Re-draft from edited transcript' }));

        await waitFor(() => {
            expect(redraftVoiceCapture).toHaveBeenCalledWith('cap-1', {
                transcript: 'Updated transcript for Friday.',
                mode: 'auto',
                confirmDestinationChange: false,
            });
        });
    });

    it('offers Create unlinked when approving a child task whose parent note was dismissed', async () => {
        commitVoiceProposals.mockResolvedValue({
            committed: [{ proposal_id: 'prop-task', kind: 'create_task', entity_type: 'task', entity_id: 't-2' }],
            note_revisions: {},
        });

        const captureWithDismissedParent: VoiceCaptureView = {
            ...sampleCapture,
            proposals: [sampleCapture.proposals![1]], // Only the child task remains after parent note was dismissed.
        };

        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <VoiceInbox captures={[captureWithDismissedParent]} people={[]} today="2026-12-23" selected="cap-1" />
            </ToastHost>,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Create 1 item' }));

        expect(commitVoiceProposals).not.toHaveBeenCalled();
        expect(screen.getByText(/linked to a dismissed note/i)).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Include note too' })).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: 'Create unlinked' }));
        await waitFor(() => {
            expect(commitVoiceProposals).toHaveBeenCalledWith(
                'run-1',
                [expect.objectContaining({ id: 'prop-task' })],
                true,
            );
        });
    });

    it('hides a deleted recording with an Undo toast and restores it if Undo is clicked', async () => {
        deleteVoiceCapture.mockResolvedValue(undefined);

        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <VoiceInbox captures={[sampleCapture]} people={[]} today="2026-12-23" selected="cap-1" />
            </ToastHost>,
        );

        fireEvent.click(screen.getByRole('button', { name: 'Delete recording' }));

        expect(deleteVoiceCapture).not.toHaveBeenCalled();
        const undoButton = await screen.findByRole('button', { name: 'Undo' });
        await waitFor(() => {
            expect(screen.queryByRole('button', { name: /Board Briefing Note/i })).toBeNull();
        });

        fireEvent.click(undoButton);

        expect(await screen.findByText('Board Briefing Note')).toBeTruthy();
        expect(deleteVoiceCapture).not.toHaveBeenCalled();
    });
});
