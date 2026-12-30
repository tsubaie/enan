use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::assistant::{self, AssistantError};
use crate::actions::assistant_proposals;
use crate::http::handlers::assistant::refused;
use crate::models::{AssistantTurn, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyAllInput {
    #[serde(default)]
    pub edits_by_id: Option<Value>,
    /// ASST-C05: the changes on screen during a call, when others of the call were left for later.
    pub only: Option<Vec<Uuid>>,
}

/// ASST-W07: apply all remaining pending proposals in one multi-record turn.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    turn: AssistantTurn,
    input: ValidRequest<ApplyAllInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(refused(locale, AssistantError::Disabled));
    }

    let mut edits_by_id = HashMap::new();
    if let Some(map) = input.edits_by_id.as_ref().and_then(Value::as_object) {
        for (key, value) in map {
            if let Ok(id) = Uuid::parse_str(key) {
                edits_by_id.insert(id, value.clone());
            }
        }
    }

    let proposals = assistant_proposals::apply_all(&user, &turn, edits_by_id, input.only.as_deref()).await?;
    Ok(Json(json!({ "proposals": proposals })).into_response())
}
