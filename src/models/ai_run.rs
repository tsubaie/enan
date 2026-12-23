use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// AI-B04, AI-B10: one metered AI run and its cost/usage accounting.
/// Contains only operational metadata and integer usage counters — never prompts, transcripts, audio, or credentials.
#[model(table = "ai_runs")]
pub struct AiRun {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub capability: String,
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    pub source_revision: Option<i64>,
    #[default]
    pub generation: i32,
    pub provider: String,
    pub model: String,
    pub destination_kind: String,
    pub destination_label: String,
    pub status: String,
    pub budget_month: String,
    #[default]
    pub reserved_micros: i64,
    #[default]
    pub actual_micros: i64,
    #[default]
    pub uncertain_micros: i64,
    #[default]
    pub input_tokens: i64,
    #[default]
    pub output_tokens: i64,
    #[default]
    pub audio_seconds: i32,
    #[default]
    pub attempts: i32,
    pub error_code: Option<String>,
    pub settled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AiRun {
    pub const STATUS_RESERVED: &str = "reserved";
    pub const STATUS_RUNNING: &str = "running";
    pub const STATUS_COMPLETED: &str = "completed";
    pub const STATUS_FAILED: &str = "failed";
    pub const STATUS_CANCELLED: &str = "cancelled";
    pub const STATUS_UNCERTAIN: &str = "uncertain";
    pub const STATUS_RECONCILED: &str = "reconciled";
}
