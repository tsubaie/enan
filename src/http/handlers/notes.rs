use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::people::saved;
use crate::actions;
use crate::actions::notes::{EditNote, NewNote, NoteFilters};
use crate::models::{Note, NotePolicy, NoteType, User};
use crate::support::locale::Locale;
use crate::support::notes::{NoteSort, NoteView};
use crate::support::tasks::today;

#[laravel::input]
#[validate(authorize(NotePolicy::view, route))]
pub struct AtRevision {
    #[validate(required)]
    pub revision: i64,
}

#[laravel::input]
#[validate(authorize(NotePolicy::view, route))]
pub struct DeleteNote {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

#[derive(Serialize)]
struct Applied {
    view: NoteView,
    sort: Option<NoteSort>,
    q: Option<String>,
    note_type: Option<NoteType>,
    tag: Option<String>,
    person: Option<Uuid>,
    committee: Option<Uuid>,
    default_view: NoteView,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<NoteFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(NotePolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let query = filters.query(viewer);
    let applied = Applied {
        view: query.view,
        sort: query.sort,
        q: query.search.clone(),
        note_type: query.note_type,
        tag: query.tag.clone(),
        person: query.person,
        committee: query.committee,
        default_view: NoteView::default(),
    };
    let counted = query.clone();
    let narrowed = filters.committee;

    Ok(inertia::render(
        "notes/Index",
        props! {
            notes => inertia::scroll_with(async move || actions::notes::list(&query, None).await),
            counts => inertia::lazy(async move || actions::notes::counts(&counted).await),
            filters => applied,
            detail => inertia::lazy(async move || actions::notes::open_record(&user, filters.panel).await),
            tags => inertia::lazy(async move || actions::notes::tags(viewer).await),
            people => inertia::lazy(actions::people::directory),
            committees => inertia::lazy(async move || actions::committees::choices(narrowed, viewer).await),
            attachable_tasks => inertia::optional(async move || actions::notes::tasks::attachable(viewer).await),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "notes", "committees", "tasks", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewNote>) -> laravel::Result<Redirect> {
    let note = actions::notes::add(&user, input).await?;

    Ok(redirect!(index).with_query([("panel", note.id.to_string())]))
}

pub async fn update(user: Authenticated<User>, note: Note, Valid(input): Valid<EditNote>) -> laravel::Result<Redirect> {
    actions::notes::change(&user, &note, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<DeleteNote>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::delete, &note).await?;

    saved(actions::notes::delete(&user, &note, input.revision, input.op).await?)
}
