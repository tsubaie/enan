use laravel::prelude::*;

use crate::actions::proposals::{self, ProposalBatch};
use crate::ai::agents::NotePlanMode;
use crate::models::{Note, NotePolicy, User};

#[laravel::input]
#[validate(authorize(NotePolicy::update, route))]
pub struct DraftNoteProposals {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub mode: NotePlanMode,
}

/// AI-B07, AI-B08: return the caller's latest non-expired proposal batch for this note.
pub async fn index(user: Authenticated<User>, note: Note) -> laravel::Result<Json<Option<ProposalBatch>>> {
    let batch = proposals::list_for_note(&user, &note).await?;

    Ok(Json(batch))
}

/// AI-B06, AI-B07, AI-B08: draft grounded task, committee decision, and tag proposals for a note.
pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<DraftNoteProposals>,
) -> laravel::Result<Json<ProposalBatch>> {
    let batch = proposals::draft_for_note(&user, &note, input.revision, input.mode).await?;

    Ok(Json(batch))
}
