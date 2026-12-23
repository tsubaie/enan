use laravel::http::sse::EventStream;
use laravel::prelude::*;

use crate::actions::note_improvements::{self, ApplyImprovement, ApplyMode};
use crate::ai::agents::NoteImprovePreset;
use crate::models::{Note, NotePolicy, User};

#[laravel::input]
#[validate(authorize(NotePolicy::update_content, route))]
pub struct StreamNoteImprovement {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub preset: NoteImprovePreset,
    #[validate(one_of(["en", "ar"]))]
    pub target_locale: Option<String>,
}

#[laravel::input]
#[validate(authorize(NotePolicy::update_content, route))]
pub struct ApplyNoteImprovement {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub mode: ApplyMode,
    #[validate(required, max_length(50000))]
    pub content: String,
    pub confirm_participant_changes: Option<bool>,
}

/// AI-B05: stream an editable note refinement via SSE, bound to the note's saved revision.
pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<StreamNoteImprovement>,
) -> laravel::Result<EventStream> {
    note_improvements::stream_improvement(&user, &note, input.revision, input.preset, input.target_locale).await
}

/// AI-B05, AI-B06: apply an approved note refinement with revision and `NOTES-B08` participant checks.
pub async fn update(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<ApplyNoteImprovement>,
) -> laravel::Result<Redirect> {
    note_improvements::apply_improvement(
        &user,
        &note,
        ApplyImprovement {
            revision: input.revision,
            mode: input.mode,
            content: input.content,
            confirm_participant_changes: input.confirm_participant_changes.unwrap_or(false),
        },
    )
    .await?;

    Ok(Redirect::back())
}
