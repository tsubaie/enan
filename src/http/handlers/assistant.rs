use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::actions::{self, assistant};
use crate::models::{AssistantThread, User};
use crate::support::locale::Locale;
use crate::support::tasks::today;

const ASSISTANT_MESSAGES: &[&str] = &[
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

fn disabled_response(locale: Locale, request: &Request) -> Response {
    let message = locale.message("assistant", "featureDisabled");
    if request.wants_json() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "code": "assistant_disabled", "message": message })),
        )
            .into_response();
    }

    inertia::render(
        "assistant/Index",
        props! {
            chat_enabled => false,
            voice_enabled => false,
            disabled_message => message,
            threads => Vec::<assistant::ThreadSummary>::new(),
            archived_threads => Vec::<assistant::ThreadSummary>::new(),
            trashed_threads => Vec::<assistant::ThreadSummary>::new(),
            assignees => Vec::<actions::people::Assignee>::new(),
            active_thread => Option::<assistant::ThreadDetail>::None,
            detail => Option::<serde_json::Value>::None,
            detail_type => Option::<String>::None,
            detail_context => Option::<assistant::AssistantPanelContext>::None,
            today => String::new(),
            messages => locale.messages(&["common", "assistant", "errors"]),
        },
    )
    .into_response()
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

    let all_threads = assistant::list_threads(&user, true).await?;
    let (archived_threads, threads): (Vec<_>, Vec<_>) = all_threads.into_iter().partition(|t| t.archived_at.is_some());
    let trashed_threads = assistant::list_trashed_threads(&user).await?;
    let assignees = actions::people::assignable().await?;
    let voice_enabled = assistant::voice_enabled_for(&user).await?;
    let viewer = user.viewer_scope().await?;
    let detail_type = panel_query
        .panel
        .and_then(|_| assistant::canonical_panel_type(panel_query.panel_type.as_deref()))
        .map(str::to_owned);
    let panel_type_for_detail = panel_query.panel_type.clone();
    let panel_id = panel_query.panel;
    let user_for_detail = user.clone();
    let panel_type_for_ctx = panel_query.panel_type.clone();
    let has_panel = panel_id.is_some();

    Ok(inertia::render(
        "assistant/Index",
        props! {
            chat_enabled => true,
            voice_enabled => voice_enabled,
            disabled_message => Option::<String>::None,
            threads => threads,
            archived_threads => archived_threads,
            trashed_threads => trashed_threads,
            assignees => assignees,
            active_thread => Option::<assistant::ThreadDetail>::None,
            detail => inertia::lazy(async move || {
                assistant::open_panel_detail(&user_for_detail, panel_type_for_detail.as_deref(), panel_id).await
            }),
            detail_type => detail_type,
            detail_context => inertia::lazy(async move || {
                if !has_panel {
                    return Ok(None);
                }
                assistant::load_panel_context(&user, panel_type_for_ctx.as_deref()).await
            }),
            attachable_tasks => inertia::optional(async move || actions::notes::tasks::attachable(viewer).await),
            today => today()?.to_string(),
            messages => locale.messages(ASSISTANT_MESSAGES),
        },
    )
    .into_response())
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
    let all_threads = assistant::list_threads(&user, true).await?;
    let (archived_threads, threads): (Vec<_>, Vec<_>) = all_threads.into_iter().partition(|t| t.archived_at.is_some());
    let trashed_threads = assistant::list_trashed_threads(&user).await?;
    let assignees = actions::people::assignable().await?;
    let voice_enabled = assistant::voice_enabled_for(&user).await?;
    let viewer = user.viewer_scope().await?;
    let detail_type = panel_query
        .panel
        .and_then(|_| assistant::canonical_panel_type(panel_query.panel_type.as_deref()))
        .map(str::to_owned);
    let panel_type_for_detail = panel_query.panel_type.clone();
    let panel_id = panel_query.panel;
    let user_for_detail = user.clone();
    let panel_type_for_ctx = panel_query.panel_type.clone();
    let has_panel = panel_id.is_some();

    Ok(inertia::render(
        "assistant/Index",
        props! {
            chat_enabled => true,
            voice_enabled => voice_enabled,
            disabled_message => Option::<String>::None,
            threads => threads,
            archived_threads => archived_threads,
            trashed_threads => trashed_threads,
            assignees => assignees,
            active_thread => Some(active_thread),
            detail => inertia::lazy(async move || {
                assistant::open_panel_detail(&user_for_detail, panel_type_for_detail.as_deref(), panel_id).await
            }),
            detail_type => detail_type,
            detail_context => inertia::lazy(async move || {
                if !has_panel {
                    return Ok(None);
                }
                assistant::load_panel_context(&user, panel_type_for_ctx.as_deref()).await
            }),
            attachable_tasks => inertia::optional(async move || actions::notes::tasks::attachable(viewer).await),
            today => today()?.to_string(),
            messages => locale.messages(ASSISTANT_MESSAGES),
        },
    )
    .into_response())
}
