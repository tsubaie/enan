use std::collections::BTreeMap;

use laravel::time::Timestamp;
use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;
use serde_json::Value;

/// Structured tool-level error returned inside `CallToolResult { isError: true }` text JSON.
/// Kept strictly separate from success-only `outputSchema`.
#[derive(Clone, Debug, Serialize)]
pub struct ToolError {
    pub code: &'static str,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Box<BTreeMap<String, Vec<String>>>>,
    pub trace_id: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_url: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

impl ToolError {
    pub fn new(code: &'static str, message: impl Into<String>, retryable: bool, trace_id: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable,
            fields: None,
            trace_id: trace_id.into().into_boxed_str(),
            review_url: None,
            expires_at: None,
        }
    }

    pub fn not_found(trace_id: &str) -> Self {
        Self::new("not_found", "The requested record could not be found.", false, trace_id)
    }

    pub fn forbidden(trace_id: &str, message: impl Into<String>) -> Self {
        Self::new("forbidden", message, false, trace_id)
    }

    pub fn validation(trace_id: &str, field: impl Into<String>, code: impl Into<String>) -> Self {
        let field_name = field.into();
        let error_code = code.into();
        let mut fields = BTreeMap::new();
        fields.insert(field_name.clone(), vec![error_code.clone()]);
        Self {
            code: "validation",
            message: format!("Invalid value for {field_name}: {error_code}."),
            retryable: false,
            fields: Some(Box::new(fields)),
            trace_id: trace_id.into(),
            review_url: None,
            expires_at: None,
        }
    }

    pub fn validation_fields(trace_id: &str, fields: BTreeMap<String, Vec<String>>) -> Self {
        Self {
            code: "validation",
            message: "One or more fields failed validation.".to_owned(),
            retryable: false,
            fields: Some(Box::new(fields)),
            trace_id: trace_id.into(),
            review_url: None,
            expires_at: None,
        }
    }

    pub fn conflict(trace_id: &str, message: impl Into<String>) -> Self {
        Self::new("conflict", message, false, trace_id)
    }

    pub fn duplicate(trace_id: &str, message: impl Into<String>) -> Self {
        Self::new("duplicate", message, false, trace_id)
    }

    pub fn open_subtasks(trace_id: &str, count: usize) -> Self {
        Self::new(
            "open_subtasks",
            format!("This task still has {count} open subtask(s). Review and retry with force=true to complete them."),
            false,
            trace_id,
        )
    }

    pub fn rule_violation(trace_id: &str, message: impl Into<String>) -> Self {
        Self::new("rule_violation", message, false, trace_id)
    }

    pub fn in_progress(trace_id: &str, message: impl Into<String>) -> Self {
        Self::new("in_progress", message, true, trace_id)
    }

    pub fn response_too_large(trace_id: &str) -> Self {
        Self::new(
            "response_too_large",
            "The response exceeded the size limit. Request a smaller page limit or select a single detail section.",
            false,
            trace_id,
        )
    }

    pub fn approval_required(trace_id: &str, review_url: String, expires_at: Timestamp) -> Self {
        Self {
            code: "approval_required",
            message: "This operation requires human review and approval in Enan before execution.".to_owned(),
            retryable: true,
            fields: None,
            trace_id: trace_id.into(),
            review_url: Some(review_url.into()),
            expires_at: Some(expires_at),
        }
    }

    pub fn unavailable(trace_id: &str) -> Self {
        Self::new(
            "unavailable",
            "The service could not complete this request right now. Please retry.",
            true,
            trace_id,
        )
    }

    pub fn outcome_unknown(trace_id: &str) -> Self {
        Self::new(
            "outcome_unknown",
            "The operation was dispatched but its final state could not be confirmed. Reuse the same request_id to check status rather than issuing a new request.",
            true,
            trace_id,
        )
    }

    pub fn into_call_result(self) -> CallToolResult {
        let text = serde_json::to_string(&self).unwrap_or_else(|_| {
            r#"{"code":"unavailable","message":"Error serialization failed","retryable":true}"#.to_owned()
        });
        CallToolResult::error(vec![ContentBlock::text(text)])
    }
}

pub type ToolResult<T = Value> = Result<T, ToolError>;

pub fn success_result(value: Value, legacy_text_only: bool) -> CallToolResult {
    if legacy_text_only {
        CallToolResult::success(vec![ContentBlock::text(value.to_string())])
    } else {
        CallToolResult::structured(value)
    }
}
