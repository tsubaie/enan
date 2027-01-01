use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::notes::{NoteCounts, NoteDetail, NoteFilters, NoteRow};
use crate::models::{Note, NotePolicy, User};
use crate::support::json_schema::{Day, Page};
use crate::support::notes::NoteView;
use crate::support::tasks::today;

#[derive(Serialize, JsonSchema)]
pub struct Notes {
    #[schemars(with = "Day")]
    today: Date,
    view: NoteView,
    counts: NoteCounts,
    #[schemars(with = "Page<NoteRow>")]
    notes: Paginator<NoteRow>,
}

/// MOBILE-B23.
pub async fn index(user: Authenticated<User>, Query(filters): Query<NoteFilters>) -> laravel::Result<Json<Notes>> {
    user.authorize(NotePolicy::view_any, ()).await?;

    let query = filters.query(user.viewer_scope().await?);
    let (notes, counts) = task::try_join!(actions::notes::list(&query, None), actions::notes::counts(&query))?;

    Ok(Json(Notes {
        today: today()?,
        view: query.view,
        counts,
        notes,
    }))
}

pub async fn show(user: Authenticated<User>, note: Note) -> laravel::Result<Json<NoteDetail>> {
    Ok(Json(
        actions::notes::open_record(&user, Some(note.id)).await?.or_abort(404)?,
    ))
}
