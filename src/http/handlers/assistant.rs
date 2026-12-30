use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::actions;
use crate::actions::assistant::{self, AssistantError};
use crate::actions::{assistant_calls, assistant_panel};
use crate::models::{AssistantThread, User};
use crate::support::locale::Locale;
use crate::support::tasks::today;

pub(super) const ASSISTANT_MESSAGES: &[&str] = &[
    "common",
    "assistant",
    "kpis",
    "tasks",
    "notes",
    "committees",
    "people",
    "errors",
];

#[laravel::query]
pub struct AssistantPanelQuery {
    pub panel_type: Option<String>,
    pub panel: Option<Uuid>,
}

/// Why the Assistant did not answer, in the reader's language.
pub(super) fn refused(locale: Locale, error: AssistantError) -> Response {
    let (status, key) = match error {
        AssistantError::Disabled => (StatusCode::FORBIDDEN, "featureDisabled"),
        AssistantError::BudgetReached => (StatusCode::TOO_MANY_REQUESTS, "budgetReached"),
        AssistantError::NotConfigured => (StatusCode::SERVICE_UNAVAILABLE, "notConfigured"),
        AssistantError::DestinationBlocked(_) => (StatusCode::SERVICE_UNAVAILABLE, "destinationBlocked"),
        AssistantError::CallUnreachable | AssistantError::CallKeyRefused => {
            (StatusCode::BAD_GATEWAY, "callProblem_unreachable")
        }
    };

    (
        status,
        Json(json!({ "code": error.code(), "message": locale.message("assistant", key) })),
    )
        .into_response()
}

fn disabled_response(locale: Locale, request: &Request) -> Response {
    if request.wants_json() {
        return refused(locale, AssistantError::Disabled);
    }

    inertia::render(
        "assistant/Index",
        props! {
            chat_enabled => false,
            calls => false,
            disabled_message => locale.message("assistant", "featureDisabled"),
            threads => Vec::<assistant::ThreadSummary>::new(),
            archived_threads => Vec::<assistant::ThreadSummary>::new(),
            trashed_threads => Vec::<assistant::ThreadSummary>::new(),
            assignees => Vec::<actions::people::Assignee>::new(),
            active_thread => Option::<assistant::ThreadDetail>::None,
            detail => Option::<serde_json::Value>::None,
            detail_type => Option::<String>::None,
            detail_context => Option::<assistant_panel::PanelContext>::None,
            today => String::new(),
            messages => locale.messages(&["common", "assistant", "errors"]),
        },
    )
    .into_response()
}

async fn page(
    user: User,
    active_thread: Option<assistant::ThreadDetail>,
    panel_query: AssistantPanelQuery,
    locale: Locale,
) -> laravel::Result<Response> {
    let AssistantPanelQuery { panel_type, panel } = panel_query;
    let threads = assistant::list_threads(&user, false).await?;
    let archived_threads = assistant::list_threads(&user, true).await?;
    let trashed_threads = assistant::list_trashed_threads(&user).await?;
    let assignees = actions::people::assignable().await?;
    let calls = assistant_calls::available_for(&user).await?;
    let viewer = user.viewer_scope().await?;
    let detail_type = panel
        .and_then(|_| assistant_panel::canonical_type(panel_type.as_deref()))
        .map(str::to_owned);
    let detail_user = user.clone();
    let detail_panel_type = panel_type.clone();

    Ok(inertia::render(
        "assistant/Index",
        props! {
            chat_enabled => true,
            disabled_message => Option::<String>::None,
            threads => threads,
            archived_threads => archived_threads,
            trashed_threads => trashed_threads,
            assignees => assignees,
            active_thread => active_thread,
            detail => inertia::lazy(async move || {
                assistant_panel::open_detail(&detail_user, detail_panel_type.as_deref(), panel).await
            }),
            detail_type => detail_type,
            detail_context => inertia::lazy(async move || {
                if panel.is_none() {
                    return Ok(None);
                }
                assistant_panel::load_context(&user, panel_type.as_deref()).await
            }),
            // ASST-C02: whether the call button stands in the text box.
            calls => calls,
            attachable_tasks => inertia::optional(async move || actions::notes::tasks::attachable(viewer).await),
            today => today()?.to_string(),
            messages => locale.messages(ASSISTANT_MESSAGES),
        },
    )
    .into_response())
}

/// ASST-B01, ASST-B03: `/assistant` full view with thread history and native entity slide-over support.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(panel_query): Query<AssistantPanelQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled_response(locale, &request));
    }

    page(user, None, panel_query, locale).await
}

/// ASST-B01, ASST-B03: `/assistant/{assistant_thread}` linkable full view for one private thread.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    Query(panel_query): Query<AssistantPanelQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled_response(locale, &request));
    }

    let active_thread = assistant::open_thread(&user, &thread).await?;
    page(user, Some(active_thread), panel_query, locale).await
}
