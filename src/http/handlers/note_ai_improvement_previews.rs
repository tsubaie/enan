use laravel::prelude::*;

use crate::actions::note_improvements::{self, ApplyMode, ParticipantDiff};
use crate::models::{Note, NotePolicy, User};

#[laravel::input]
#[validate(authorize(NotePolicy::update_content, route))]
pub struct PreviewNoteImprovement {
    #[validate(required)]
    pub mode: ApplyMode,
    #[validate(max_length(50000))]
    pub content: Option<String>,
}

/// AI-B06: server-side `NOTES-B08` participant access diff for an edited preview before applying.
pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<PreviewNoteImprovement>,
) -> laravel::Result<Json<ParticipantDiff>> {
    let diff =
        note_improvements::participant_diff(&user, &note, input.mode, input.content.as_deref().unwrap_or_default())
            .await?;

    Ok(Json(diff))
}
