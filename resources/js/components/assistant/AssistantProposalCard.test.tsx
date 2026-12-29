import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AssistantProposalCard } from './AssistantProposalCard';
import type { AssistantProposalView } from './types';

afterEach(cleanup);

function makeProposal(overrides: Partial<AssistantProposalView> = {}): AssistantProposalView {
    return {
        id: 'prop-1',
        turn_id: 'turn-1',
        thread_id: 'thread-1',
        kind: 'create_task',
        status: 'pending',
        position: 0,
        target: null,
        result: null,
        before_snapshot: {},
        payload: {
            title: 'Follow up on committee recommendations',
            due_date: '2026-12-31',
            priority: 'high',
        },
        warnings: [],
        has_blocking_warning: false,
        error_code: null,
        applied_at: null,
        undone_at: null,
        discarded_at: null,
        ...overrides,
    };
}

test('ASST-W02: single Action Proposal Card supports inline Edit details, Apply, and Discard', () => {
    const onApply = vi.fn();
    const onDiscard = vi.fn();

    renderWithMessages(
        <AssistantProposalCard
            turnId="turn-1"
            proposals={[makeProposal()]}
            assignees={[{ id: 'p-1', name: 'Sara Al-Otaibi' }]}
            onApply={onApply}
            onDiscard={onDiscard}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(screen.getByText('Create task')).toBeTruthy();
    expect(screen.getByText('Follow up on committee recommendations')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Edit details' }));
    const titleInput = screen.getByDisplayValue('Follow up on committee recommendations');
    fireEvent.change(titleInput, { target: { value: 'Updated task title' } });

    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    expect(onApply).toHaveBeenCalledWith(expect.objectContaining({ id: 'prop-1' }), { title: 'Updated task title' });

    fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    expect(onDiscard).toHaveBeenCalledTimes(1);
});

test('ASST-W03: ambiguous owner keeps Apply disabled until a candidate is chosen and duplicate link opens peek', () => {
    const onApply = vi.fn();
    const onOpenCitation = vi.fn();

    const proposal = makeProposal({
        has_blocking_warning: true,
        warnings: [
            {
                code: 'ambiguous_owner',
                blocking: true,
                field: 'owner_id',
                candidates: [
                    { id: 'sara-1', label: 'Sara Al-Otaibi' },
                    { id: 'sara-2', label: 'Sara Al-Qahtani' },
                ],
            },
            {
                code: 'resolved_date',
                blocking: false,
                field: 'due_date',
                resolved_value: '2026-12-31',
            },
            {
                code: 'possible_duplicate',
                blocking: false,
                duplicates: [{ entity_type: 'task', id: 'dup-1', title: 'Existing committee follow-up' }],
            },
        ],
    });

    renderWithMessages(
        <AssistantProposalCard
            turnId="turn-1"
            proposals={[proposal]}
            onApply={onApply}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={onOpenCitation}
        />,
    );

    const applyButton = screen.getByRole('button', { name: 'Apply' });
    expect(applyButton.hasAttribute('disabled')).toBe(true);
    expect(screen.getByText('Proposed date: 2026-12-31')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Open Existing committee follow-up' }));
    expect(onOpenCitation).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Sara Al-Otaibi' }));
    expect(applyButton.hasAttribute('disabled')).toBe(false);

    fireEvent.click(applyButton);
    expect(onApply).toHaveBeenCalledWith(expect.objectContaining({ id: 'prop-1' }), { owner_id: 'sara-1' });
});

test('ASST-W07: multi-record proposals group in one card with per-row Discard and Apply all', () => {
    const onApplyAll = vi.fn();
    const onDiscard = vi.fn();

    renderWithMessages(
        <AssistantProposalCard
            turnId="turn-9"
            proposals={[
                makeProposal({ id: 'p1', position: 0, payload: { title: 'Task A' } }),
                makeProposal({
                    id: 'p2',
                    position: 1,
                    kind: 'update_task',
                    before_snapshot: { title: 'Old B' },
                    payload: { title: 'New B' },
                }),
            ]}
            onApply={vi.fn()}
            onDiscard={onDiscard}
            onApplyAll={onApplyAll}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(screen.getByText('2 proposed actions')).toBeTruthy();
    expect(screen.getByText('Old B')).toBeTruthy();
    expect(screen.getByText('New B')).toBeTruthy();

    const discardButtons = screen.getAllByRole('button', { name: 'Discard' });
    expect(discardButtons).toHaveLength(2);
    fireEvent.click(discardButtons[0]);
    expect(onDiscard).toHaveBeenCalledWith(expect.objectContaining({ id: 'p1' }));

    fireEvent.click(screen.getByRole('button', { name: 'Apply all' }));
    expect(onApplyAll).toHaveBeenCalledWith('turn-9', {});
});
