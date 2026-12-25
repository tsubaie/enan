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

    it('VOICE-B08 / VOICE-B09: renders create_note, parent dependency chip, audio timestamp seek, Save for later, and Open link', () => {
        const onSeekAudio = vi.fn();
        const onOpenEntity = vi.fn();
        const onUpdatePayload = vi.fn();
        const onSaveForLater = vi.fn();

        const voiceProposals: ProposalCard[] = [
            {
                id: 'note-prop',
                run_id: 'run-v1',
                generation: 1,
                kind: 'create_note',
                status: 'approved',
                position: 0,
                depends_on_id: null,
                payload: {
                    title: 'Q4 Executive Briefing',
                    content: 'Budget aligned at 2.4M SAR.',
                    note_date: '2026-12-24',
                    tags: ['Finance'],
                    evidence_timestamp_seconds: 14,
                },
                source_quote: 'Budget aligned at 2.4M SAR',
                warnings: [],
                default_selected: false,
                result_entity_type: 'note',
                result_entity_id: 'note-123',
            },
            {
                id: 'task-prop',
                run_id: 'run-v1',
                generation: 1,
                kind: 'create_task',
                status: 'pending',
                position: 1,
                depends_on_id: 'note-prop',
                payload: {
                    title: 'Send revised deck',
                    due_date: '2026-12-28',
                    evidence_timestamp_seconds: 42,
                },
                source_quote: 'Send revised deck before Monday',
                warnings: [],
                default_selected: true,
                result_entity_type: null,
                result_entity_id: null,
            },
            {
                id: 'draft-note-prop',
                run_id: 'run-v1',
                generation: 1,
                kind: 'create_note',
                status: 'pending',
                position: 2,
                depends_on_id: null,
                payload: {
                    title: 'Draft follow-up note',
                    content: 'Notes from hall conversation.',
                    note_date: '2026-12-24',
                    tags: ['Ops'],
                },
                source_quote: null,
                warnings: [],
                default_selected: true,
                result_entity_type: null,
                result_entity_id: null,
            },
        ];

        renderWithMessages(
            <ProposalReviewPanel
                title="Suggested items"
                today="2026-12-24"
                proposals={voiceProposals}
                selectedIds={new Set(['task-prop', 'draft-note-prop'])}
                people={[]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                hideClose={true}
                showSaveForLaterButton={true}
                onToggleSelect={vi.fn()}
                onUpdatePayload={onUpdatePayload}
                onDismiss={vi.fn()}
                onCommit={vi.fn()}
                onRedraft={vi.fn()}
                onSaveForLater={onSaveForLater}
                onSeekAudio={onSeekAudio}
                onOpenEntity={onOpenEntity}
            />,
        );

        // Approved create_note renders Open link.
        fireEvent.click(screen.getByRole('button', { name: 'Open' }));
        expect(onOpenEntity).toHaveBeenCalledWith('note', 'note-123');

        // Child task shows Linked to note chip and clickable 00:42 timestamp seek button.
        expect(screen.getByText('Linked to note')).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: '00:42' }));
        expect(onSeekAudio).toHaveBeenCalledWith(42);

        // Pending create_note edits inline when Edit details is clicked.
        fireEvent.click(screen.getAllByRole('button', { name: 'Edit details' })[1]);
        const noteTitle = screen.getByRole<HTMLInputElement>('textbox', { name: 'Note title' });
        fireEvent.change(noteTitle, { target: { value: 'Updated hall note' } });
        expect(onUpdatePayload).toHaveBeenCalledWith(
            'draft-note-prop',
            expect.objectContaining({ title: 'Updated hall note' }),
        );

        // Save for later button works cleanly in Voice Inbox mode.
        fireEvent.click(screen.getByRole('button', { name: 'Save for later' }));
        expect(onSaveForLater).toHaveBeenCalledTimes(1);
    });

    it('renders and edits create_kpi_reading (with duplicate overwrite opt-in) and create_comment proposals', () => {
        const onUpdatePayload = vi.fn();
        const stage6Proposals: ProposalCard[] = [
            {
                id: 'kpi-prop',
                run_id: 'run-s6',
                generation: 1,
                kind: 'create_kpi_reading',
                status: 'pending',
                position: 0,
                depends_on_id: null,
                payload: {
                    kpi_id: 'kpi-1',
                    kpi_name: 'Completion Rate',
                    kpi_unit: 'percent',
                    reading_date: '2026-12-23',
                    value: '92.5',
                    note: 'End of quarter',
                    overwrite: false,
                },
                source_quote: 'Completion rate reached 92.5%',
                warnings: [{ code: 'duplicate_kpi_reading' }],
                default_selected: false,
                result_entity_type: null,
                result_entity_id: null,
            },
            {
                id: 'comment-prop',
                run_id: 'run-s6',
                generation: 1,
                kind: 'create_comment',
                status: 'pending',
                position: 1,
                depends_on_id: null,
                payload: {
                    entity_type: 'task',
                    entity_id: 'task-1',
                    entity_label: 'Review Q4 plan',
                    body: 'Ready for next week.',
                },
                source_quote: 'Comment on Review Q4 plan',
                warnings: [],
                default_selected: true,
                result_entity_type: null,
                result_entity_id: null,
            },
        ];

        renderWithMessages(
            <ProposalReviewPanel
                title="Suggested items"
                today="2026-12-23"
                proposals={stage6Proposals}
                selectedIds={new Set(['comment-prop'])}
                people={[]}
                kpis={[{ id: 'kpi-1', name: 'Completion Rate', unit: 'percent' }]}
                commentTargets={[{ entity_type: 'task', id: 'task-1', label: 'Review Q4 plan' }]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                onToggleSelect={vi.fn()}
                onUpdatePayload={onUpdatePayload}
                onDismiss={vi.fn()}
                onCommit={vi.fn()}
                onRedraft={vi.fn()}
                onSaveForLater={vi.fn()}
            />,
        );

        expect(screen.getByText('Completion Rate · 92.5%')).toBeTruthy();
        expect(screen.getByText('A reading already exists on this date')).toBeTruthy();
        expect(screen.getByText('Ready for next week.')).toBeTruthy();

        // Clicking the duplicate warning opens the KPI editor where overwrite can be explicitly enabled.
        fireEvent.click(screen.getByText('A reading already exists on this date'));
        fireEvent.click(screen.getByRole('checkbox', { name: /replace the existing reading on this date/i }));
        expect(onUpdatePayload).toHaveBeenCalledWith('kpi-prop', expect.objectContaining({ overwrite: true }));

        // Editing the comment proposal updates its body cleanly.
        fireEvent.click(screen.getAllByRole('button', { name: 'Edit details' })[0]);
        const commentBox = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Comment' });
        fireEvent.change(commentBox, { target: { value: 'Updated executive comment.' } });
        expect(onUpdatePayload).toHaveBeenCalledWith(
            'comment-prop',
            expect.objectContaining({ body: 'Updated executive comment.' }),
        );
    });

    it('keeps unclear_date visible on fallback-dated KPI readings and exposes overwrite toggle in editor', () => {
        const onUpdatePayload = vi.fn();
        const kpiProposal: ProposalCard = {
            id: 'kpi-unclear',
            run_id: 'run-2',
            generation: 1,
            kind: 'create_kpi_reading',
            status: 'pending',
            position: 0,
            depends_on_id: null,
            payload: {
                kpi_id: 'kpi-1',
                kpi_name: 'Completion Rate',
                kpi_unit: 'percent',
                reading_date: '2026-12-23',
                value: '80',
                note: null,
                overwrite: false,
            },
            source_quote: null,
            warnings: [{ code: 'unclear_date' }],
            default_selected: false,
            result_entity_type: null,
            result_entity_id: null,
        };

        renderWithMessages(
            <ProposalReviewPanel
                title="Suggested items"
                today="2026-12-23"
                proposals={[kpiProposal]}
                selectedIds={new Set()}
                people={[]}
                kpis={[{ id: 'kpi-1', name: 'Completion Rate', unit: 'percent' }]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                onToggleSelect={vi.fn()}
                onUpdatePayload={onUpdatePayload}
                onDismiss={vi.fn()}
                onCommit={vi.fn()}
                onRedraft={vi.fn()}
                onSaveForLater={vi.fn()}
            />,
        );

        // Fallback reading_date must not hide the unclear_date warning before the user edits the date.
        expect(screen.getByText('Date unclear — confirm or set manually')).toBeTruthy();

        // Opening the editor still exposes the Replace checkbox even when duplicate_kpi_reading was not initially warned.
        fireEvent.click(screen.getByText('Date unclear — confirm or set manually'));
        fireEvent.click(screen.getByRole('checkbox', { name: /replace the existing reading on this date/i }));
        expect(onUpdatePayload).toHaveBeenCalledWith('kpi-unclear', expect.objectContaining({ overwrite: true }));
    });

    it('AI-B17: possible_duplicate warning lets the user open the existing record or create anyway', () => {
        const onToggleSelect = vi.fn();
        const onOpenEntity = vi.fn();

        const duplicateTask: ProposalCard = {
            id: 'dup-task-1',
            run_id: 'run-dup',
            generation: 1,
            kind: 'create_task',
            status: 'pending',
            position: 0,
            depends_on_id: null,
            payload: { title: 'Review quarterly budget' },
            source_quote: 'Review quarterly budget',
            warnings: [
                {
                    code: 'possible_duplicate',
                    matches: [
                        {
                            entity_type: 'task',
                            id: 'existing-task-42',
                            title: 'مراجعة الميزانية الربعية',
                        },
                    ],
                },
            ],
            default_selected: false,
            result_entity_type: null,
            result_entity_id: null,
        };

        const duplicateDecision: ProposalCard = {
            id: 'dup-dec-1',
            run_id: 'run-dup',
            generation: 1,
            kind: 'create_committee_decision',
            status: 'pending',
            position: 1,
            depends_on_id: null,
            payload: { committee_id: 'comm-7', committee_name: 'Finance Committee', title: 'Approve Q4 cap' },
            source_quote: 'Approve Q4 cap',
            warnings: [
                {
                    code: 'possible_duplicate',
                    matches: [
                        {
                            entity_type: 'committee_decision',
                            id: 'existing-dec-9',
                            title: 'FIN-2026-01 · اعتماد سقف الإنفاق',
                            committee_id: 'comm-7',
                        },
                    ],
                },
            ],
            default_selected: false,
            result_entity_type: null,
            result_entity_id: null,
        };

        renderWithMessages(
            <ProposalReviewPanel
                title="Suggested items"
                today="2026-12-23"
                proposals={[duplicateTask, duplicateDecision]}
                selectedIds={new Set()}
                people={[]}
                loading={false}
                committing={false}
                stale={false}
                error={null}
                onToggleSelect={onToggleSelect}
                onUpdatePayload={vi.fn()}
                onDismiss={vi.fn()}
                onCommit={vi.fn()}
                onRedraft={vi.fn()}
                onSaveForLater={vi.fn()}
                onOpenEntity={onOpenEntity}
            />,
        );

        expect(screen.getByText('مراجعة الميزانية الربعية')).toBeTruthy();
        expect(screen.getByText('FIN-2026-01 · اعتماد سقف الإنفاق')).toBeTruthy();

        const openButtons = screen.getAllByRole('button', { name: 'Open existing' });
        fireEvent.click(openButtons[0]);
        expect(onOpenEntity).toHaveBeenCalledWith('task', 'existing-task-42');

        fireEvent.click(openButtons[1]);
        expect(onOpenEntity).toHaveBeenCalledWith('committee', 'comm-7');

        const createAnywayButtons = screen.getAllByRole('button', { name: 'Create anyway' });
        fireEvent.click(createAnywayButtons[0]);
        expect(onToggleSelect).toHaveBeenCalledWith('dup-task-1');
    });
});
