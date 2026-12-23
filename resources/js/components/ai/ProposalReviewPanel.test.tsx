import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { ProposalReviewPanel, type ProposalCard } from './ProposalReviewPanel';

afterEach(cleanup);

const sampleProposals: ProposalCard[] = [
    {
        id: 'prop-1',
        run_id: 'run-1',
        generation: 1,
        kind: 'create_task',
        status: 'pending',
        position: 0,
        depends_on_id: null,
        payload: {
            title: 'Prepare Q4 slides',
            owner_id: null,
            owner_name: 'Ali',
            due_date: null,
            priority: 'high',
        },
        source_quote: 'Ali will prepare Q4 slides soon.',
        warnings: [{ code: 'ambiguous_owner', candidates: ['Ali Ahmed', 'Ali Hassan'] }, { code: 'unclear_date' }],
        default_selected: false,
        result_entity_type: null,
        result_entity_id: null,
    },
    {
        id: 'prop-2',
        run_id: 'run-1',
        generation: 1,
        kind: 'create_committee_decision',
        status: 'pending',
        position: 1,
        depends_on_id: null,
        payload: {
            committee_id: 'c1',
            committee_name: 'Finance Committee',
            title: 'Approve AI budget',
            rationale: 'Tentatively discussed',
            decision_date: '2026-12-23',
        },
        source_quote: 'We could approve the AI budget next week.',
        warnings: [{ code: 'tentative_proposal' }],
        default_selected: false,
        result_entity_type: null,
        result_entity_id: null,
    },
    {
        id: 'prop-3',
        run_id: 'run-1',
        generation: 1,
        kind: 'note_tags',
        status: 'pending',
        position: 2,
        depends_on_id: null,
        payload: {
            note_id: 'n1',
            tags: [
                { name: 'Finance', is_existing: true, selected: true },
                { name: 'Q4 Review', is_existing: false, selected: false },
            ],
            remaining_slots: 1,
            current_tag_count: 4,
        },
        source_quote: 'Finance committee Q4 review',
        warnings: [],
        default_selected: true,
        result_entity_type: null,
        result_entity_id: null,
    },
];

describe('ProposalReviewPanel', () => {
    it('AI-B07: opens in calm reading mode, resolves candidates in 1 click, edits on demand, and enforces tag cap', () => {
        const onToggleSelect = vi.fn();
        const onSelectAll = vi.fn();
        const onUpdatePayload = vi.fn();
        const onDismiss = vi.fn();
        const onCommit = vi.fn();

        renderWithMessages(
            <ProposalReviewPanel
                title="Extract tasks & decisions"
                today="2026-12-23"
                proposals={sampleProposals}
                selectedIds={new Set(['prop-1', 'prop-3'])}
                people={[
                    { id: 'p1', full_name: 'Ali Ahmed' },
                    { id: 'p2', full_name: 'Ali Hassan' },
                ]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                onToggleSelect={onToggleSelect}
                onSelectAll={onSelectAll}
                onUpdatePayload={onUpdatePayload}
                onDismiss={onDismiss}
                onCommit={onCommit}
                onRedraft={vi.fn()}
                onSaveForLater={vi.fn()}
            />,
        );

        // Reading mode by default: no form inputs cluttering the screen until Edit is clicked.
        expect(screen.queryByRole('textbox', { name: 'Task title' })).toBeNull();
        expect(screen.getByText('Prepare Q4 slides')).toBeTruthy();
        expect(screen.getByText(/Multiple matching people/i)).toBeTruthy();
        expect(screen.getByText(/Date unclear/i)).toBeTruthy();
        expect(screen.getByText(/Tentative proposal/i)).toBeTruthy();

        // 1-click candidate chip resolves ambiguous owner directly in reading mode.
        fireEvent.click(screen.getByRole('button', { name: 'Ali Hassan' }));
        expect(onUpdatePayload).toHaveBeenCalledWith(
            'prop-1',
            expect.objectContaining({ owner_id: 'p2', owner_name: 'Ali Hassan' }),
        );

        // Source quote hidden until Show source is clicked.
        expect(screen.queryByText(/Ali will prepare Q4 slides/i)).toBeNull();
        fireEvent.click(screen.getAllByRole('button', { name: 'Show source' })[0]);
        expect(screen.getByText(/Ali will prepare Q4 slides/i)).toBeTruthy();

        // Clicking Edit opens inline controls for that card only.
        fireEvent.click(screen.getAllByRole('button', { name: 'Edit details' })[0]);
        const titleInput = screen.getByRole<HTMLInputElement>('textbox', { name: 'Task title' });
        fireEvent.change(titleInput, { target: { value: 'Finalize Q4 slides' } });
        expect(onUpdatePayload).toHaveBeenCalledWith(
            'prop-1',
            expect.objectContaining({ title: 'Finalize Q4 slides' }),
        );

        // Tag cap (remaining_slots: 1, 1 already selected) disables adding a second tag until one is unselected.
        const newTagButton = screen.getByRole<HTMLButtonElement>('button', { name: /#Q4 Review/i });
        expect(newTagButton.disabled).toBe(true);

        // Select all button selects every pending proposal.
        fireEvent.click(screen.getByRole('button', { name: 'Select all' }));
        expect(onSelectAll).toHaveBeenCalledWith(['prop-1', 'prop-2', 'prop-3']);

        // Primary button reflects selected count and calls onCommit.
        const commitBtn = screen.getByRole<HTMLButtonElement>('button', { name: 'Create 2 items' });
        expect(commitBtn.disabled).toBe(false);
        fireEvent.click(commitBtn);
        expect(onCommit).toHaveBeenCalledTimes(1);

        // Dismiss triggers callback for the specific proposal.
        fireEvent.click(screen.getAllByRole('button', { name: 'Dismiss suggestion' })[0]);
        expect(onDismiss).toHaveBeenCalledWith('prop-1');
    });

    it('AI-B08: marks approved items as Created and hides edit/dismiss controls', () => {
        const approved: ProposalCard = {
            ...sampleProposals[0],
            status: 'approved',
            result_entity_type: 'task',
            result_entity_id: 'task-1',
        };

        renderWithMessages(
            <ProposalReviewPanel
                title="Extract tasks & decisions"
                today="2026-12-23"
                proposals={[approved]}
                selectedIds={new Set()}
                people={[]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                onToggleSelect={vi.fn()}
                onUpdatePayload={vi.fn()}
                onDismiss={vi.fn()}
                onCommit={vi.fn()}
                onRedraft={vi.fn()}
                onSaveForLater={vi.fn()}
            />,
        );

        expect(screen.getByText('Created')).toBeTruthy();
        expect(screen.queryByRole('button', { name: 'Edit details' })).toBeNull();
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply selected' }).disabled).toBe(true);
    });
});
