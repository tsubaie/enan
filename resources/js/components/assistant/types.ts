export type CitationRef = {
    entity_type: string;
    id: string;
    committee_id?: string | null;
    title: string;
};

export type ToolActivityStep = {
    area: string;
    source_count: number;
    records: CitationRef[];
};

export type ContextPillView = {
    entity_type: string;
    id: string;
    title: string;
};

export type ThreadSummary = {
    id: string;
    title: string;
    context: ContextPillView | null;
    archived_at: string | null;
    deleted_at: string | null;
    last_activity_at: string;
    created_at: string;
    snippet?: string | null;
    /** An action the Assistant proposed there still waits for the reader. */
    to_review: boolean;
};

export type TurnRole = 'user' | 'assistant' | 'call_summary';
export type TurnStatus = 'completed' | 'stopped' | 'failed';

export type KpiVisualStatus = 'on_target' | 'near_target' | 'off_target' | 'no_data' | 'stale' | 'no_target';

/** How a KPI stood at one moment. */
export type KpiStanding = { status: KpiVisualStatus; achievement: number | null };

export type VisualCard = KpiStanding & {
    kind: 'kpi';
    id: string;
    title: string;
    /** ASST-B11: how the KPI stands today, only when it reads differently from the card. */
    now: KpiStanding | null;
};

/** ASST-B11: the cards are from an earlier day, or were never saved and show today's figures. */
export type ResultsNote = { kind: 'captured'; day: string } | { kind: 'current' };

export type AssistantProposalKind =
    | 'create_task'
    | 'update_task'
    | 'complete_task'
    | 'reopen_task'
    | 'draft_note'
    | 'update_note'
    | 'add_kpi_reading'
    | 'add_comment'
    | 'create_subtask'
    | 'update_kpi_owner'
    | 'set_kpi_targets';

export type AssistantProposalStatus = 'pending' | 'applied' | 'discarded' | 'undone' | 'failed' | 'stale';

export type ProposalCandidate = {
    id: string;
    label: string;
    subtitle?: string | null;
};

export type ProposalDuplicateRef = {
    entity_type: string;
    id: string;
    title: string;
};

export type AssistantProposalWarning = {
    code: string;
    blocking: boolean;
    field?: string | null;
    resolved_value?: string | null;
    source_text?: string | null;
    candidates?: ProposalCandidate[];
    duplicates?: ProposalDuplicateRef[];
};

export type AssistantProposalView = {
    id: string;
    turn_id: string;
    thread_id: string;
    kind: AssistantProposalKind;
    status: AssistantProposalStatus;
    position: number;
    target: CitationRef | null;
    result: CitationRef | null;
    /** The record is gone or no longer the reader's to see, so the card has none of it. */
    hidden?: boolean;
    before_snapshot: Record<string, unknown>;
    payload: Record<string, unknown>;
    warnings: AssistantProposalWarning[];
    has_blocking_warning: boolean;
    error_code: string | null;
    applied_at: string | null;
    undone_at: string | null;
    discarded_at: string | null;
};

export type CallLine = { who: 'user' | 'assistant'; text: string };

export type CallSummary = {
    seconds: number;
    takeaways: string[];
    transcript: CallLine[];
};

export type TurnView = {
    id: string;
    role: TurnRole;
    content: string;
    status: TurnStatus;
    tool_activity: ToolActivityStep[];
    citations: CitationRef[];
    visuals?: VisualCard[];
    results_note?: ResultsNote | null;
    proposals?: AssistantProposalView[];
    /** Set on a `call_summary` turn. */
    call?: CallSummary | null;
    created_at: string;
};

export type ThreadDetail = ThreadSummary & {
    turns: TurnView[];
};
