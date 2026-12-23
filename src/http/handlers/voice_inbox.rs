use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::User;
use crate::support::locale::Locale;
use crate::support::tasks::today;

#[laravel::query]
pub struct VoiceInboxQuery {
    pub capture: Option<Uuid>,
}

/// VOICE-B09: personal voice inbox scoped strictly to the authenticated recorder.
pub async fn index(
    user: Authenticated<User>,
    Query(query): Query<VoiceInboxQuery>,
    request: Request,
) -> laravel::Result<Page> {
    let viewer = user.viewer_scope().await?;

    Ok(inertia::render(
        "voice/Index",
        props! {
            captures => inertia::lazy(async move || actions::voice_captures::inbox(&user).await),
            people => inertia::lazy(actions::people::assignable),
            committees => inertia::lazy(async move || actions::committees::choices(None, viewer).await),
            tags => inertia::lazy(async move || {
                Ok::<Vec<String>, laravel::Error>(
                    actions::notes::tags(viewer).await?.into_iter().map(|entry| entry.tag).collect(),
                )
            }),
            today => today()?,
            selected => query.capture,
            messages => Locale::of(&request).messages(&["common", "voice", "notes", "tasks", "committees", "errors"]),
        },
    ))
}
