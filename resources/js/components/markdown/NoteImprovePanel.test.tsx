import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { NoteImprovePanel, type ParticipantDiff } from './NoteImprovePanel';

afterEach(cleanup);

function renderPanel(overrides: Partial<React.ComponentProps<typeof NoteImprovePanel>> = {}) {
    const props: React.ComponentProps<typeof NoteImprovePanel> = {
        presetLabel: 'Format as meeting minutes',
        original: 'Rough bullet about Q3 budget.',
        originalHtml: '<p>Rough bullet about Q3 budget.</p>',
        proposed: '## Discussion\n- Discussed Q3 budget.',
        proposedHtml: '<h2>Discussion</h2><ul><li>Discussed Q3 budget.</li></ul>',
        onProposedChange: vi.fn(),
        streaming: false,
        complete: true,
        stale: false,
        error: null,
        applying: false,
        mode: 'replace',
        onModeChange: vi.fn(),
        participants: { added: [], removed: [], can_change_participants: true },
        participantsChecking: false,
        confirmedParticipants: false,
        onConfirmedParticipantsChange: vi.fn(),
        onApply: vi.fn(),
        onRegenerate: vi.fn(),
        onDiscard: vi.fn(),
        ...overrides,
    };

    renderWithMessages(<NoteImprovePanel {...props} />);
    return props;
}

describe('NoteImprovePanel', () => {
    it('AI-B05: opens in reading mode by default, edits on demand, switches tabs, and discards cleanly', () => {
        const props = renderPanel();

        // Reading mode by default: rendered heading/list, no raw textarea until Edit is clicked.
        expect(screen.queryByRole('textbox', { name: 'Proposed' })).toBeNull();
        expect(screen.getByRole('heading', { level: 2, name: 'Discussion' })).toBeTruthy();
        expect(screen.getByText('Discussed Q3 budget.')).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
        const editor = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Proposed' });
        expect(editor.value).toContain('Discussed Q3 budget.');
        fireEvent.change(editor, { target: { value: '## Discussion\n- Edited Q3 budget.' } });
        expect(props.onProposedChange).toHaveBeenCalledWith('## Discussion\n- Edited Q3 budget.');

        fireEvent.click(screen.getByRole('button', { name: 'Read' }));
        expect(screen.queryByRole('textbox', { name: 'Proposed' })).toBeNull();

        fireEvent.click(screen.getByRole('radio', { name: 'Changes' }));
        expect(screen.getByRole('region', { name: 'Changes' }).textContent).toContain('Rough');
        expect(screen.getByRole('region', { name: 'Changes' }).textContent).toContain('Discussed');

        fireEvent.click(screen.getByRole('radio', { name: 'Original' }));
        expect(screen.getByRole('region', { name: 'Original' }).textContent).toContain('Rough bullet about Q3 budget.');

        fireEvent.click(screen.getAllByRole('button', { name: 'Discard' })[0]);
        expect(props.onDiscard).toHaveBeenCalledTimes(1);
    });

    it('AI-B05: never allows applying a partial stream or a stale preview', () => {
        renderPanel({ streaming: true, complete: false, proposed: 'Partial...' });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
        cleanup();

        renderPanel({
            streaming: false,
            complete: false,
            error: 'Generation was interrupted before finishing. Nothing was applied.',
        });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
        cleanup();

        const staleProps = renderPanel({ stale: true });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
        expect(screen.getByText(/The note changed since this preview started/i)).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: 'Regenerate from latest' }));
        expect(staleProps.onRegenerate).toHaveBeenCalledTimes(1);
    });

    it('AI-B06: requires confirmation for authorized participant changes and blocks content-only editors', () => {
        const participants: ParticipantDiff = {
            added: [{ id: 'p1', full_name: 'Sara' }],
            removed: [{ id: 'p2', full_name: 'Ali Hassan' }],
            can_change_participants: true,
        };

        const props = renderPanel({ participants, confirmedParticipants: false });
        expect(screen.getByText('Sara')).toBeTruthy();
        expect(screen.getByText('Ali Hassan')).toBeTruthy();
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);

        fireEvent.click(screen.getByRole('checkbox', { name: /Confirm these participant access changes/i }));
        expect(props.onConfirmedParticipantsChange).toHaveBeenCalledWith(true);
        cleanup();

        renderPanel({
            participants: { ...participants, can_change_participants: false },
            confirmedParticipants: true,
        });
        expect(screen.getByText(/Only the note creator can change who has access/i)).toBeTruthy();
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
        cleanup();

        // Failed participant preview check (`participants: null`) also blocks Apply.
        renderPanel({ participants: null });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
    });
});
