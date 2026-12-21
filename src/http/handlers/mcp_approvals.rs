use laravel::http::{Response, StatusCode};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::oauth_authorizations::with_sensitive_page_headers;
use crate::mcp::approvals::{BrowserDecisionOutcome, decide_in_browser, load_for_browser};
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct ApprovalDecision {
    #[validate(required, one_of(["approve", "deny"]))]
    pub decision: String,
}

/// Read-only browser preview of a pending sensitive MCP operation (`GET /mcp/approvals/{token}`).
pub async fn show(
    user: Authenticated<User>,
    Params(token): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(approval) = load_for_browser(&user, &token).await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    let page = inertia::render(
        "mcp/Approval",
        props! {
            approval => approval,
            messages => Locale::of(&request).messages(&["common", "mcp", "errors"]),
        },
    );

    Ok(with_sensitive_page_headers(page.into_response()))
}

/// CSRF-protected browser approval or denial (`POST /mcp/approvals/{token}`).
pub async fn store(
    user: Authenticated<User>,
    Params(token): Params<String>,
    Valid(input): Valid<ApprovalDecision>,
) -> laravel::Result<Response> {
    let approve = input.decision == "approve";

    match decide_in_browser(&user, &token, approve).await? {
        BrowserDecisionOutcome::NotFound => Ok(StatusCode::NOT_FOUND.into_response()),
        BrowserDecisionOutcome::InvalidState(reason) => {
            inertia::flash("mcp_approval_error", reason)?;
            Ok(with_sensitive_page_headers(Redirect::back().into_response()))
        }
        BrowserDecisionOutcome::Approved => {
            inertia::flash("status", "mcp-approved")?;
            Ok(with_sensitive_page_headers(Redirect::back().into_response()))
        }
        BrowserDecisionOutcome::Denied => {
            inertia::flash("status", "mcp-denied")?;
            Ok(with_sensitive_page_headers(Redirect::back().into_response()))
        }
        BrowserDecisionOutcome::UserCreated {
            user_id,
            name,
            email,
            temporary_password,
        } => {
            // Flashed ONCE to the admin's authenticated browser session; never returned to MCP.
            inertia::flash(
                "created_user",
                json!({
                    "id": user_id,
                    "name": name,
                    "email": email,
                    "temporary_password": temporary_password,
                }),
            )?;
            inertia::flash("status", "mcp-user-created")?;
            Ok(with_sensitive_page_headers(Redirect::back().into_response()))
        }
    }
}
