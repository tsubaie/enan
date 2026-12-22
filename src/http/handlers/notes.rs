use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Serialize;

use super::people::saved;
use crate::actions;
use crate::actions::notes::{EditNote, NewNote, NoteDetail, NoteQuery};
use crate::models::{Committee, CommitteePolicy, Note, NotePolicy, NoteType, User, ViewerScope};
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

#[laravel::query]
pub struct NoteFilters {
    view: Option<NoteView>,
    sort: Option<NoteSort>,
    #[validate(max_length(200))]
    q: Option<String>,
    note_type: Option<NoteType>,
    #[validate(max_length(50))]
    tag: Option<String>,
    person: Option<Uuid>,
    committee: Option<Uuid>,
    panel: Option<Uuid>,
}

impl NoteFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> NoteQuery {
        NoteQuery {
            view: self.view.unwrap_or_default(),
            sort: self.sort,
            search: self.q.clone(),
            note_type: self.note_type,
            tag: self.tag.clone(),
            person: self.person,
            committee: self.committee,
            viewer,
        }
    }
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
            detail => inertia::lazy(async move || open_record(&user, filters.panel).await),
            tags => inertia::lazy(async move || actions::notes::tags(viewer).await),
            people => inertia::lazy(actions::people::directory),
            committees => inertia::lazy(async move || actions::committees::choices(narrowed, viewer).await),
            attachable_tasks => inertia::optional(async move || actions::notes::tasks::attachable(viewer).await),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "notes", "committees", "tasks", "errors"]),
        },
    ))
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<NoteDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(note) = Note::find(id).await? else {
        return Ok(None);
    };

    if !user.can(NotePolicy::view, &note).await? {
        return Ok(None);
    }

    actions::notes::detail(note, user).await.map(Some)
}

/// What the page and the connector (MCP-B18) both do with a new note.
pub async fn add(user: &User, input: NewNote) -> laravel::Result<Note> {
    if let Some(committee_id) = input.committee_id
        && let Some(committee) = Committee::find(committee_id).await?
    {
        user.authorize(CommitteePolicy::view, &committee).await?;
    }

    actions::notes::create(user, input).await
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewNote>) -> laravel::Result<Redirect> {
    let note = add(&user, input).await?;

    Ok(redirect!(index).with_query([("panel", note.id.to_string())]))
}

/// What the page and the connector (MCP-B18) both do with an edit.
pub async fn change(user: &User, note: &Note, input: EditNote) -> laravel::Result<i64> {
    if input.content_only() {
        user.authorize(NotePolicy::update_content, note).await?;
    } else {
        user.authorize(NotePolicy::update, note).await?;
    }

    if let Some(Some(committee_id)) = input.committee_id.present()
        && Some(*committee_id) != note.committee_id
        && let Some(committee) = Committee::find(*committee_id).await?
    {
        user.authorize(CommitteePolicy::view, &committee).await?;
    }

    if actions::notes::over_tagged(note, &input) {
        invalid!(tags => "rule_violation");
    }
    if !actions::committees::takes_work(input.committee_id.present(), note.committee_id).await? {
        invalid!(committee_id => "archived");
    }

    let Some(revision) = actions::notes::update(user, note, input).await? else {
        invalid!(revision => "conflict");
    };

    Ok(revision)
}

pub async fn update(user: Authenticated<User>, note: Note, Valid(input): Valid<EditNote>) -> laravel::Result<Redirect> {
    change(&user, &note, input).await?;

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
