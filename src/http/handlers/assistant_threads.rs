use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::assistant;
use crate::models::{AssistantThread, AssistantThreadPolicy, User};
use crate::support::locale::Locale;

#[laravel::query]
pub struct ThreadListQuery {
    pub archived: Option<bool>,
    pub q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateThreadInput {
    #[validate(max_length(40))]
    pub context_entity_type: Option<String>,
    pub context_entity_id: Option<Uuid>,
}

#[laravel::input]
#[validate(authorize(AssistantThreadPolicy::update, route))]
pub struct UpdateThreadInput {
    #[validate(max_length(120))]
    pub title: Option<String>,
    pub clear_context: Option<bool>,
    #[validate(max_length(40))]
    pub context_entity_type: Option<String>,
    pub context_entity_id: Option<Uuid>,
}

fn disabled(locale: Locale) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "code": "assistant_disabled",
            "message": locale.message("assistant", "featureDisabled"),
        })),
    )
        .into_response()
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ThreadListQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let threads = if let Some(q) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        assistant::search_threads(&user, q).await?
    } else {
        assistant::list_threads(&user, query.archived.unwrap_or(false)).await?
    };
    Ok(Json(json!({ "threads": threads })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<CreateThreadInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let thread = assistant::create_thread(&user, input.context_entity_type.as_deref(), input.context_entity_id).await?;

    Ok((StatusCode::CREATED, Json(json!({ "thread": thread }))).into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let detail = assistant::open_thread(&user, &thread).await?;
    Ok(Json(json!({ "thread": detail })).into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    input: ValidRequest<UpdateThreadInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let updated = assistant::update_thread(
        &user,
        thread,
        input.title.clone(),
        input.clear_context.unwrap_or(false),
        input.context_entity_type.as_deref(),
        input.context_entity_id,
    )
    .await?;

    Ok(Json(json!({ "thread": updated })).into_response())
}

/// Move a private Assistant thread to Trash (soft-delete, undoable).
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let trashed = assistant::trash_thread(&user, thread).await?;
    Ok(Json(json!({ "deleted_at": trashed.deleted_at })).into_response())
}
