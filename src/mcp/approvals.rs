use laravel::crypt;
use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::oauth::generate_secret;
use crate::actions::users::{self, DirectoryLink};
use crate::config::mcp::Mcp;
use crate::mcp::McpRequestContext;
use crate::mcp::errors::{ToolError, ToolResult};
use crate::models::{
    AccessScope, Committee, CommitteeDecision, CommitteeMember, Kpi, KpiReading, McpApproval, McpApprovalState,
    McpReceiptState, McpWriteReceipt, Note, OAuthClient, OAuthGrant, Objective, Person, Role, Task, User,
};

/// One entity version captured at approval creation time and re-verified atomically at execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectedVersion {
    pub kind: String,
    pub id: Uuid,
    pub revision: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApprovalReviewPayload {
    pub tool: String,
    pub title: String,
    pub summary: String,
    pub effects: Vec<String>,
    pub browser_executes: bool,
    /// Only populated for `users_create`, where the browser POST executes the action directly and
    /// flashes the temporary password once. Purged to NULL immediately on completion/denial/expiry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_create: Option<BrowserUserCreatePayload>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrowserUserCreatePayload {
    pub name: String,
    pub email: String,
    pub role: Role,
    pub access_scope: AccessScope,
    pub directory: String,
    pub person_id: Option<Uuid>,
}

#[derive(Clone, Debug)]
pub struct ApprovalSpec {
    pub affected_versions: Vec<AffectedVersion>,
    pub review: ApprovalReviewPayload,
}

/// Checks if an approval already exists for `(grant_id, tool, request_id)` and is approved & fresh,
/// or creates a new pending approval and returns `Err(ToolError::approval_required(...))`.
pub async fn ensure_approved(
    ctx: &McpRequestContext,
    tool: &str,
    request_id: Uuid,
    args_digest: &str,
    spec: ApprovalSpec,
) -> ToolResult<(Uuid, Vec<AffectedVersion>)> {
    let now = laravel::now().timestamp();

    let existing = McpApproval::first_where(
        McpApproval::grant_id.eq(ctx.principal.grant_id)
            & McpApproval::tool.eq(tool)
            & McpApproval::request_id.eq(request_id),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    if let Some(approval) = existing {
        if approval.args_digest != args_digest {
            return Err(ToolError::conflict(
                &ctx.trace_id,
                "This request_id already has an approval proposal with different arguments.",
            ));
        }

        if approval.expires_at <= now {
            if approval.review_payload.is_some() {
                let _ = McpApproval::query()
                    .filter(McpApproval::id.eq(approval.id))
                    .update()
                    .review_payload(None::<String>)
                    .await;
            }
            return Err(ToolError::conflict(
                &ctx.trace_id,
                "The approval request has expired. Submit a new request_id to try again.",
            ));
        }

        match approval.state {
            McpApprovalState::Pending => {
                let url = format!("{}/mcp/approvals/{}", ctx.config.origin, approval.approval_token);
                return Err(ToolError::approval_required(&ctx.trace_id, url, approval.expires_at));
            }
            McpApprovalState::Denied => {
                return Err(ToolError::forbidden(
                    &ctx.trace_id,
                    "This operation was denied during browser review.",
                ));
            }
            McpApprovalState::Consumed => {
                return Err(ToolError::conflict(
                    &ctx.trace_id,
                    "This approval has already been consumed.",
                ));
            }
            McpApprovalState::Approved => {
                let versions: Vec<AffectedVersion> =
                    serde_json::from_value(approval.affected_versions).unwrap_or_default();
                return Ok((approval.id, versions));
            }
        }
    }

    let token = generate_secret("apr_").map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let encrypted =
        crypt::encrypt_string(&serde_json::to_string(&spec.review).map_err(|_| ToolError::unavailable(&ctx.trace_id))?)
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let expires_at = now + (Mcp::current().approval_ttl_seconds as i64).seconds();
    let versions_json = serde_json::to_value(&spec.affected_versions).unwrap_or_else(|_| json!([]));

    create!(McpApproval {
        approval_token: token.as_str(),
        grant_id: ctx.principal.grant_id,
        tool: tool,
        request_id: request_id,
        actor_id: ctx.user.id,
        client_id: ctx.principal.client_db_id,
        args_digest: args_digest,
        affected_versions: versions_json,
        review_payload: Some(encrypted),
        state: McpApprovalState::Pending,
        expires_at: expires_at,
    })
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let url = format!("{}/mcp/approvals/{token}", ctx.config.origin);
    Err(ToolError::approval_required(&ctx.trace_id, url, expires_at))
}

/// Atomically re-verifies grant, approval state, expiry, and affected entity versions inside the
/// outer write transaction, marks the approval `Consumed`, and purges `review_payload`.
pub async fn consume_approved_in_tx(
    ctx: &McpRequestContext,
    approval_id: Uuid,
    expected_versions: &[AffectedVersion],
) -> laravel::Result<ToolResult<()>> {
    let now = laravel::now().timestamp();
    let Some(approval) = McpApproval::query()
        .filter(McpApproval::id.eq(approval_id))
        .lock_for_update()
        .first()
        .await?
    else {
        return Ok(Err(ToolError::conflict(&ctx.trace_id, "Approval record missing.")));
    };

    if approval.state != McpApprovalState::Approved
        || approval.expires_at <= now
        || approval.actor_id != ctx.user.id
        || approval.grant_id != ctx.principal.grant_id
    {
        return Ok(Err(ToolError::conflict(
            &ctx.trace_id,
            "Approval is no longer valid or has expired.",
        )));
    }

    if !versions_still_match(expected_versions).await? {
        return Ok(Err(ToolError::conflict(
            &ctx.trace_id,
            "One or more affected records changed after approval was granted.",
        )));
    }

    McpApproval::query()
        .filter(McpApproval::id.eq(approval.id))
        .update()
        .state(McpApprovalState::Consumed)
        .consumed_at(now)
        .review_payload(None::<String>)
        .await?;

    Ok(Ok(()))
}

/// Verifies every captured `(kind, id, revision)` still matches the current live row revision.
pub async fn versions_still_match(versions: &[AffectedVersion]) -> laravel::Result<bool> {
    for item in versions {
        let current: Option<i64> = match item.kind.as_str() {
            "task" => Task::first_where(Task::id.eq(item.id)).await?.map(|r| r.revision),
            "note" => Note::first_where(Note::id.eq(item.id)).await?.map(|r| r.revision),
            "committee" => Committee::first_where(Committee::id.eq(item.id))
                .await?
                .map(|r| r.revision),
            "committee_member" => CommitteeMember::first_where(CommitteeMember::id.eq(item.id))
                .await?
                .map(|r| r.revision),
            "committee_decision" => CommitteeDecision::first_where(CommitteeDecision::id.eq(item.id))
                .await?
                .map(|r| r.revision),
            "kpi" => Kpi::first_where(Kpi::id.eq(item.id)).await?.map(|r| r.revision),
            "kpi_reading" => KpiReading::first_where(KpiReading::id.eq(item.id))
                .await?
                .map(|r| r.revision),
            "objective" => Objective::first_where(Objective::id.eq(item.id))
                .await?
                .map(|r| r.revision),
            "person" => Person::first_where(Person::id.eq(item.id)).await?.map(|r| r.revision),
            "user" => User::first_where(User::id.eq(item.id)).await?.map(|r| r.revision),
            _ => Some(item.revision),
        };
        if current != Some(item.revision) {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(Debug, Serialize)]
pub struct BrowserApprovalView {
    pub token: String,
    pub tool: String,
    pub client_name: String,
    pub state: McpApprovalState,
    pub expires_at: Timestamp,
    pub expired: bool,
    pub review: Option<ApprovalReviewPayload>,
}

/// Loads an approval for browser preview (`GET /mcp/approvals/{token}` — strictly read-only!).
pub async fn load_for_browser(user: &User, token: &str) -> laravel::Result<Option<BrowserApprovalView>> {
    let Some(approval) =
        McpApproval::first_where(McpApproval::approval_token.eq(token) & McpApproval::actor_id.eq(user.id)).await?
    else {
        return Ok(None);
    };

    let client_name = OAuthClient::first_where(OAuthClient::id.eq(approval.client_id))
        .await?
        .map(|c| c.client_name)
        .unwrap_or_else(|| "MCP Client".to_owned());

    let now = laravel::now().timestamp();
    let expired = approval.expires_at <= now;
    let review = if !expired && approval.state == McpApprovalState::Pending {
        approval
            .review_payload
            .as_deref()
            .and_then(|enc| crypt::decrypt_string(enc).ok())
            .and_then(|raw| serde_json::from_str::<ApprovalReviewPayload>(&raw).ok())
    } else {
        None
    };

    Ok(Some(BrowserApprovalView {
        token: approval.approval_token,
        tool: approval.tool,
        client_name,
        state: approval.state,
        expires_at: approval.expires_at,
        expired,
        review,
    }))
}

#[derive(Debug)]
pub enum BrowserDecisionOutcome {
    NotFound,
    InvalidState(&'static str),
    Approved,
    Denied,
    /// Special `users_create` browser-only execution: executed once, receipt committed, temp password returned ONCE.
    UserCreated {
        user_id: Uuid,
        name: String,
        email: String,
        temporary_password: String,
    },
}

/// Applies the signed-in actor's CSRF-protected browser approval or denial (`POST /mcp/approvals/{token}`).
pub async fn decide_in_browser(user: &User, token: &str, approve: bool) -> laravel::Result<BrowserDecisionOutcome> {
    let now = laravel::now().timestamp();
    let receipt_expires_at = now + (Mcp::current().receipt_ttl_hours as i64).hours();

    db::transaction(async |_| {
        let Some(approval) = McpApproval::query()
            .filter(McpApproval::approval_token.eq(token) & McpApproval::actor_id.eq(user.id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(BrowserDecisionOutcome::NotFound);
        };

        if approval.state != McpApprovalState::Pending {
            return Ok(BrowserDecisionOutcome::InvalidState("already_decided"));
        }

        if approval.expires_at <= now {
            McpApproval::query()
                .filter(McpApproval::id.eq(approval.id))
                .update()
                .review_payload(None::<String>)
                .await?;
            return Ok(BrowserDecisionOutcome::InvalidState("expired"));
        }

        let Some(grant) = OAuthGrant::first_where(
            OAuthGrant::id.eq(approval.grant_id) & OAuthGrant::revoked_at.is_null() & OAuthGrant::expires_at.gt(now),
        )
        .await?
        else {
            McpApproval::query()
                .filter(McpApproval::id.eq(approval.id))
                .update()
                .state(McpApprovalState::Denied)
                .decided_at(now)
                .review_payload(None::<String>)
                .await?;
            return Ok(BrowserDecisionOutcome::InvalidState("grant_revoked"));
        };

        if !approve {
            McpApproval::query()
                .filter(McpApproval::id.eq(approval.id))
                .update()
                .state(McpApprovalState::Denied)
                .decided_at(now)
                .review_payload(None::<String>)
                .await?;
            return Ok(BrowserDecisionOutcome::Denied);
        }

        let versions: Vec<AffectedVersion> =
            serde_json::from_value(approval.affected_versions.clone()).unwrap_or_default();
        if !versions_still_match(&versions).await? {
            return Ok(BrowserDecisionOutcome::InvalidState("stale_version"));
        }

        let review = approval
            .review_payload
            .as_deref()
            .and_then(|enc| crypt::decrypt_string(enc).ok())
            .and_then(|raw| serde_json::from_str::<ApprovalReviewPayload>(&raw).ok());

        // Special §5.6 / §6 rule: `users_create` executes once right here in the browser POST,
        // commits its write receipt, consumes the approval, and flashes the one-time password ONLY in browser!
        if approval.tool == "users_create"
            && let Some(payload) = review.as_ref().and_then(|r| r.user_create.as_ref())
        {
            if !user.is_admin() {
                return Ok(BrowserDecisionOutcome::InvalidState("forbidden"));
            }

            let dir_link = match payload.directory.as_str() {
                "create" => DirectoryLink::Create,
                "link" => match payload.person_id {
                    Some(pid) => DirectoryLink::Link(pid),
                    None => return Ok(BrowserDecisionOutcome::InvalidState("validation")),
                },
                "none" => DirectoryLink::None,
                _ => return Ok(BrowserDecisionOutcome::InvalidState("validation")),
            };

            // Check case-insensitive email uniqueness before creating.
            let email_lower = payload.email.to_ascii_lowercase();
            let email_taken = db::query!("SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(email) = {email_lower})")
                .scalar::<bool>()
                .await?
                .unwrap_or(false);
            if email_taken {
                return Ok(BrowserDecisionOutcome::InvalidState("email_taken"));
            }

            let (created, temp_password) = match users::create(
                user,
                &payload.name,
                &email_lower,
                payload.role,
                payload.access_scope,
                dir_link,
            )
            .await?
            {
                Ok(pair) => pair,
                Err(_) => return Ok(BrowserDecisionOutcome::InvalidState("person_taken")),
            };

            let receipt_outcome = json!({
                "request_id": approval.request_id,
                "ok": true,
                "id": created.id,
                "revision": created.revision,
            });

            create!(McpWriteReceipt {
                grant_id: grant.id,
                tool: "users_create",
                request_id: approval.request_id,
                args_digest: approval.args_digest.as_str(),
                state: McpReceiptState::Committed,
                outcome: Some(receipt_outcome),
                expires_at: receipt_expires_at,
            })
            .await?;

            McpApproval::query()
                .filter(McpApproval::id.eq(approval.id))
                .update()
                .state(McpApprovalState::Consumed)
                .decided_at(now)
                .consumed_at(now)
                .review_payload(None::<String>)
                .await?;

            return Ok(BrowserDecisionOutcome::UserCreated {
                user_id: created.id,
                name: created.name,
                email: created.email,
                temporary_password: temp_password,
            });
        }

        // Ordinary approval: mark Approved and purge review payload so retry executes atomically.
        McpApproval::query()
            .filter(McpApproval::id.eq(approval.id))
            .update()
            .state(McpApprovalState::Approved)
            .decided_at(now)
            .review_payload(None::<String>)
            .await?;

        Ok(BrowserDecisionOutcome::Approved)
    })
    .await
}
