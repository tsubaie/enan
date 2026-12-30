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
            today="2026-12-29"
            turnId="turn-1"
            proposals={[makeProposal()]}
            assignees={[{ id: 'p-1', name: 'Sara', full_name: 'Sara Al-Otaibi', color_hue: null, initials: 'SO' }]}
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
            today="2026-12-29"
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
    expect(screen.getByText('Proposed date: Dec 31, 2026')).toBeTruthy();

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
            today="2026-12-29"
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

    expect(screen.getByText('2 actions to review')).toBeTruthy();
    expect(screen.getByText('Old B')).toBeTruthy();
    expect(screen.getByText('New B')).toBeTruthy();

    const discardButtons = screen.getAllByRole('button', { name: 'Discard' });
    expect(discardButtons).toHaveLength(2);
    fireEvent.click(discardButtons[0]);
    expect(onDiscard).toHaveBeenCalledWith(expect.objectContaining({ id: 'p1' }));

    fireEvent.click(screen.getByRole('button', { name: 'Apply all' }));
    expect(onApplyAll).toHaveBeenCalledWith('turn-9', {});
});

test('ASST-W08: a target card names each period with its days, and an edit keeps the period', () => {
    const onApply = vi.fn();
    const row = { key: '2027-Q1', year: 2027, period: 1, ended: false, target_value: '95' };

    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={[
                makeProposal({
                    kind: 'set_kpi_targets',
                    before_snapshot: { targets: [{ key: '2027-Q1', target_value: '90.0000' }] },
                    payload: { unit: 'percent', frequency: 'quarterly', targets: [row] },
                }),
            ]}
            onApply={onApply}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(screen.getByText('Q1 2027')).toBeTruthy();
    expect(screen.getByText('January 1, 2027 to March 31, 2027')).toBeTruthy();
    expect(screen.getByText('90%')).toBeTruthy();
    expect(screen.getByText('95%')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Edit details' }));
    const field = screen.getByRole('textbox', { name: 'Target for Q1 2027' });
    const apply = screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' });
    fireEvent.change(field, { target: { value: '' } });
    expect(apply.disabled).toBe(true);
    fireEvent.change(field, { target: { value: '96' } });
    fireEvent.click(apply);
    expect(onApply).toHaveBeenCalledWith(expect.anything(), { targets: [{ ...row, target_value: '96' }] });
});

function renderCard(proposals: AssistantProposalView[]) {
    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={proposals}
            onApply={vi.fn()}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );
}

test('ASST-W07: the group header counts only the cards still waiting, and says when none are', () => {
    const done = makeProposal({ id: 'p1', status: 'applied' });
    renderCard([done, makeProposal({ id: 'p2', position: 1 })]);
    expect(screen.getByText('1 action to review')).toBeTruthy();
    cleanup();

    renderCard([done, makeProposal({ id: 'p2', position: 1, status: 'discarded' })]);
    expect(screen.getByText('All actions handled')).toBeTruthy();
});

test('ASST-W03: a reading with no date, and text past its limit, cannot be applied', () => {
    renderCard([makeProposal({ kind: 'add_kpi_reading', payload: { value: '50', reading_date: null } })]);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
    cleanup();

    renderCard([
        makeProposal({
            payload: { title: 'abcdef' },
            has_blocking_warning: true,
            warnings: [{ code: 'too_long', blocking: true, field: 'title', resolved_value: '5' }],
        }),
    ]);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
    expect(screen.getByText(/5 characters at most/)).toBeTruthy();
});

test('ASST-W02: completing a task says how many open subtasks go with it', () => {
    renderCard([makeProposal({ kind: 'complete_task', payload: {}, before_snapshot: { open_subtasks: 2 } })]);
    expect(screen.getByText('2 open subtasks will be completed too')).toBeTruthy();
});

test('ASST-W03: a reading moved to another day no longer says it replaces one', () => {
    const warnings = [
        {
            code: 'duplicate_reading_date',
            blocking: false,
            field: 'reading_date',
            resolved_value: '88',
            source_text: '2026-12-01',
        },
    ];
    const reading = (reading_date: string) =>
        makeProposal({
            kind: 'add_kpi_reading',
            payload: { value: '50', reading_date },
            before_snapshot: { existing_date_value: '88' },
            warnings,
        });

    renderCard([reading('2026-12-01')]);
    expect(screen.getByText(/A reading already exists on this date/)).toBeTruthy();
    cleanup();

    renderCard([reading('2026-12-02')]);
    expect(screen.queryByText(/A reading already exists on this date/)).toBeNull();
    expect(screen.queryByText('88')).toBeNull();
});

test('ASST-W04: a completion names the status it changes', () => {
    renderCard([makeProposal({ kind: 'complete_task', payload: {}, before_snapshot: { status: 'next_action' } })]);

    expect(screen.getByText('Next action')).toBeTruthy();
    expect(screen.queryByText('next_action')).toBeNull();
});

test('ASST-W02: a task card is edited with the same pickers as a task', () => {
    renderCard([
        makeProposal({
            payload: { title: 'Follow up', owner_id: 'gone', owner_name: 'Sara', priority: 'high', due_date: null },
        }),
    ]);
    fireEvent.click(screen.getByRole('button', { name: 'Edit details' }));

    // Someone who can no longer be chosen is still named.
    expect(screen.getByRole('combobox', { name: 'Assignee' }).textContent).toContain('Sara');
    expect(screen.getByRole('combobox', { name: 'Priority' }).textContent).toContain('High');
    expect(screen.getByRole('button', { name: 'Due date' }).textContent).toContain('No date');
    expect(document.querySelector('select, input[type="date"]')).toBeNull();
});

test('ASST-W02: an owner taken off the card is no longer named', async () => {
    const people = Array.from({ length: 10 }, (_, index) => ({
        id: `p-${index}`,
        name: `Person ${index}`,
        full_name: `Person ${index}`,
        color_hue: null,
        initials: null,
    }));
    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={[makeProposal({ payload: { title: 'Follow up', owner_id: 'p-9', owner_name: 'Sara' } })]}
            assignees={people}
            onApply={vi.fn()}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );
    expect(screen.getByText('Person 9')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Edit details' }));
    fireEvent.click(screen.getByRole('button', { name: 'Assignee' }));
    fireEvent.click(await screen.findByRole('option', { name: 'Unassigned' }));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(screen.queryByText('Person 9')).toBeNull();
    expect(screen.queryByText('Sara')).toBeNull();
});

test('ASST-W02: a card names the committee it changes and writes its dates in words', () => {
    renderCard([
        makeProposal({
            kind: 'update_task',
            before_snapshot: { committee_id: 'c-1', committee_name: 'Audit', due_date: '2026-12-30' },
            payload: { committee_id: 'c-2', committee_name: 'Risk', due_date: '2026-12-31' },
        }),
    ]);
    for (const shown of ['Audit', 'Risk', 'Dec 30, 2026', 'Dec 31, 2026']) {
        expect(screen.getByText(shown)).toBeTruthy();
    }
    cleanup();

    renderCard([
        makeProposal({
            kind: 'draft_note',
            payload: { title: 'Minutes', note_date: '2026-12-31', committee_id: 'c-2', committee_name: 'Risk' },
        }),
    ]);
    expect(screen.getByText('Risk')).toBeTruthy();
    expect(screen.getByText('Dec 31, 2026')).toBeTruthy();
});

test('ASST-W02: a note card shows the whole text it would save, its type and its source', () => {
    const note = (content: string) =>
        makeProposal({
            kind: 'update_note',
            before_snapshot: { title: 'Minutes', content: 'One\nTwo\nThree\nFour' },
            payload: { title: 'Minutes', content },
        });
    renderCard([note('One\nTwo\nThree\nFour\n\nFive')]);
    expect(screen.getByText('Added text')).toBeTruthy();
    expect(screen.getByText('Five')).toBeTruthy();
    expect(screen.queryByText('Current')).toBeNull();
    cleanup();

    renderCard([note('Rewritten')]);
    expect(screen.getByText('Current')).toBeTruthy();
    expect(screen.getByText('Rewritten')).toBeTruthy();
    cleanup();

    renderCard([
        makeProposal({ kind: 'draft_note', payload: { title: 'Minutes', note_type: 'board_meeting' } }),
        makeProposal({ id: 'prop-2', payload: { title: 'Follow up', source_note_title: 'Budget talk' } }),
    ]);
    expect(screen.getByText('Board meeting')).toBeTruthy();
    expect(screen.getByText('Budget talk')).toBeTruthy();
});

const card = (proposal: AssistantProposalView) =>
    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={[proposal]}
            assignees={[]}
            onApply={vi.fn()}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );
const apply = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' });

test('ASST-W02: editing a change starts from what the record holds, and a task keeps a title', () => {
    card(
        makeProposal({
            kind: 'update_task',
            before_snapshot: { title: 'Budget review', description: 'Second quarter', priority: 'low' },
            payload: { priority: 'high' },
        }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Edit details' }));
    expect(screen.getByDisplayValue('Second quarter')).toBeTruthy();
    expect(apply().disabled).toBe(false);
    fireEvent.change(screen.getByDisplayValue('Budget review'), { target: { value: ' ' } });
    expect(apply().disabled).toBe(true);
});

test('ASST-B02: a card about a record the reader can no longer open can only be discarded', () => {
    card(makeProposal({ kind: 'update_task', hidden: true, before_snapshot: {}, payload: {} }));

    expect(screen.getByText('This record is no longer available.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit details' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Discard' })).toBeTruthy();
    expect(screen.queryByRole<HTMLButtonElement>('button', { name: 'Apply' })?.disabled ?? true).toBe(true);
});

test('ASST-W07: a record that is gone does not hold back Apply all', () => {
    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={[makeProposal(), makeProposal({ id: 'prop-2', kind: 'update_task', hidden: true, payload: {} })]}
            assignees={[]}
            onApply={vi.fn()}
            onDiscard={vi.fn()}
            onApplyAll={vi.fn()}
            onOpenCitation={vi.fn()}
        />,
    );

    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply all' }).disabled).toBe(false);
});

function duringCall(proposals: AssistantProposalView[]) {
    const on = { onApply: vi.fn(), onApplyAll: vi.fn(), onLater: vi.fn() };
    renderWithMessages(
        <AssistantProposalCard
            today="2026-12-29"
            turnId="turn-1"
            proposals={proposals}
            onDiscard={vi.fn()}
            onOpenCitation={vi.fn()}
            {...on}
        />,
    );
    return on;
}

test('ASST-C05: during a call one task is applied by voice or tap, with the person chosen on the card, or left for later', () => {
    const on = duringCall([
        makeProposal({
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
            ],
        }),
    ]);
    expect(screen.queryByText('Say “Yes, apply it”, or tap Apply.')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Discard' })).toBeNull();

    const apply = screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' });
    expect(apply.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: /Al-Otaibi/ }));
    expect(screen.getByText('Say “Yes, apply it”, or tap Apply.')).toBeTruthy();
    fireEvent.click(apply);
    expect(on.onApply).toHaveBeenCalledWith(expect.objectContaining({ id: 'prop-1' }), { owner_id: 'sara-1' });

    fireEvent.click(screen.getByRole('button', { name: 'Review after call' }));
    expect(on.onLater).toHaveBeenCalled();
});

test('ASST-C05: during a call a change to a record that can no longer be seen is not offered', () => {
    duringCall([makeProposal({ kind: 'complete_task', hidden: true })]);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
    expect(screen.queryByText('Say “Yes, apply it”, or tap Apply.')).toBeNull();
});

test('ASST-C05: during a call a card with something missing says it can be finished after the call', () => {
    duringCall([
        makeProposal({
            kind: 'add_kpi_reading',
            payload: { value: null, reading_date: '2026-12-29' },
            has_blocking_warning: true,
            warnings: [{ code: 'missing_required', blocking: true, field: 'value' }],
        }),
    ]);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Apply' }).disabled).toBe(true);
    expect(
        screen.getByText('This can’t be applied as it is. Choose what the card asks for, or review it after the call.'),
    ).toBeTruthy();
    expect(screen.queryByText('This change requires tap confirmation.')).toBeNull();
});

test('ASST-C05: a KPI reading and several changes at once ask for a tap', () => {
    duringCall([makeProposal({ kind: 'add_kpi_reading', payload: { value: '91', reading_date: '2026-12-29' } })]);
    expect(screen.getByText('This change requires tap confirmation.')).toBeTruthy();
    cleanup();

    const on = duringCall([makeProposal(), makeProposal({ id: 'prop-2', position: 1 })]);
    expect(screen.getByText('This change requires tap confirmation.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Apply all' }));
    expect(on.onApplyAll).toHaveBeenCalledWith('turn-1', {});
});
