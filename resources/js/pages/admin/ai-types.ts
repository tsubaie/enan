export type AiSlotId = 'text_primary' | 'text_fallback' | 'speech_primary' | 'speech_fallback' | 'embedding_primary';
export type AiModality = 'text' | 'speech' | 'embedding';
export type AiProviderId =
    | 'openrouter'
    | 'openai'
    | 'anthropic'
    | 'gemini'
    | 'elevenlabs'
    | 'ollama'
    | 'openai_compatible';

export type ModelCapabilities = {
    streaming: boolean;
    structured_output: boolean;
    tools: boolean;
    transcription: boolean;
    embeddings: boolean;
    mixed_ar_en: boolean;
    diarization: boolean;
};

export type ModelPricing =
    | { kind: 'local_free' }
    | { kind: 'text_tokens'; input_micros_per_million: number; output_micros_per_million: number }
    | { kind: 'audio_minutes'; micros_per_minute: number }
    | { kind: 'embedding_tokens'; input_micros_per_million: number };

export type QualifiedModel = {
    provider: AiProviderId;
    modality: AiModality;
    model: string;
    label: string;
    retires_on: string | null;
    estimated_price: boolean;
    recommended: boolean;
    capabilities: ModelCapabilities;
    pricing: ModelPricing;
};

export type ConnectionStatus = {
    provider: AiProviderId;
    credentials_unreadable: boolean;
    endpoint_blocked_reason: string | null;
    destination_label: string | null;
    base_url: string | null;
    is_local: boolean;
};

export type SlotStatus = {
    slot: AiSlotId;
    modality: AiModality;
    configured: boolean;
    credentials_unreadable: boolean;
    endpoint_blocked_reason: string | null;
    provider: AiProviderId | null;
    model: string | null;
    destination_label: string | null;
    is_local: boolean;
    capabilities: ModelCapabilities | null;
    pricing: ModelPricing | null;
    estimated_price: boolean;
    last_tested_at: string | null;
    last_test_ok: boolean | null;
    last_test_error: string | null;
    updated_at: string | null;
};

export type DestinationEntry = {
    configured: boolean;
    blocked_by_local_only: boolean;
    unusable_reason: string | null;
    provider: AiProviderId | null;
    model: string | null;
    destination_kind: 'local' | 'external' | null;
    destination_label: string | null;
};

export type CapabilityUsageRow = {
    capability: string;
    run_count: number;
    spent_micros: number;
    input_tokens: number;
    output_tokens: number;
    audio_seconds: number;
};

export type UncertainRunSummary = {
    id: string;
    capability: string;
    provider: string;
    model: string;
    uncertain_micros: number;
    created_at: string;
};

export type FeatureBudgetUsage = {
    limit_micros: number | null;
    spent_micros: number;
    reserved_micros: number;
    remaining_micros: number | null;
    limit_reached: boolean;
    run_count: number;
};

export type MonthlyUsageSummary = {
    month: string;
    limit_micros: number | null;
    warning_percent: number;
    spent_micros: number;
    reserved_micros: number;
    uncertain_micros: number;
    remaining_micros: number | null;
    approaching_limit: boolean;
    limit_reached: boolean;
    uncertain_run_count: number;
    uncertain_runs: UncertainRunSummary[];
    by_capability: CapabilityUsageRow[];
    assistant_chat: FeatureBudgetUsage;
    assistant_call: FeatureBudgetUsage;
};

export type EligibleModuleCount = {
    module: 'tasks' | 'notes' | 'people' | 'committees' | 'committee_decisions' | 'kpis';
    count: number;
};

export type SemanticSearchOverview = {
    refinement_target: string | null;
    refinement_enabled: boolean;
    aliases_enabled: boolean;
    aliases_indexed: number;
    aliases_failed: number;
    pgvector_available: boolean;
    enabled: boolean;
    paused: boolean;
    needs_reapproval: boolean;
    eligible_modules: EligibleModuleCount[];
    total_eligible_records: number;
    indexed_records: number;
    indexing_in_progress: boolean;
    estimated_backfill_micros: number | null;
    estimated_price: boolean;
};

export type AiOverview = {
    connections: ConnectionStatus[];
    slots: SlotStatus[];
    destinations: {
        local_only: boolean;
        failover_enabled: boolean;
        text: DestinationEntry;
        speech: DestinationEntry;
        embedding: DestinationEntry;
    };
    semantic_search: SemanticSearchOverview;
    usage: MonthlyUsageSummary;
    catalog: QualifiedModel[];
    allow_private: boolean;
    approved_local_endpoints: string[];
    members: { id: string; name: string }[];
};
