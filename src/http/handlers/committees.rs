use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Serialize;

use crate::actions;
use crate::actions::committees::{CommitteeDetail, CommitteeQuery, EditCommittee, NewCommittee, Write};
use crate::models::{Committee, CommitteePolicy, CommitteeScope, User, ViewerScope};
use crate::support::committees::{CommitteeSort, CommitteeView};
use crate::support::locale::Locale;
use crate::support::tasks::today;

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct DeleteCommittee {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

#[laravel::query]
pub struct CommitteeFilters {
    view: Option<CommitteeView>,
    #[validate(max_length(500))]
    q: Option<String>,
    scope: Option<CommitteeScope>,
    sort: Option<CommitteeSort>,
    panel: Option<Uuid>,
}

impl CommitteeFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> CommitteeQuery {
        CommitteeQuery {
            view: self.view.unwrap_or_default(),
            search: self.q.clone(),
            scope: self.scope,
            sort: self.sort,
            viewer,
        }
    }
}

#[derive(Serialize)]
struct Applied {
    view: CommitteeView,
    q: Option<String>,
    scope: Option<CommitteeScope>,
    sort: Option<CommitteeSort>,
    default_view: CommitteeView,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<CommitteeFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(CommitteePolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let query = filters.query(viewer);
    let applied = Applied {
        view: query.view,
        q: query.search.clone(),
        scope: query.scope,
        sort: query.sort,
        default_view: CommitteeView::default(),
    };
    let counted = query.clone();

    Ok(inertia::render(
        "committees/Index",
        props! {
            committees => inertia::scroll_with(async move || actions::committees::list(&query, None).await),
            counts => inertia::lazy(async move || actions::committees::counts(&counted).await),
            filters => applied,
            detail => inertia::lazy(async move || open_record(&user, filters.panel).await),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "committees", "tasks", "notes", "errors"]),
        },
    ))
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<CommitteeDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(committee) = Committee::find(id).await? else {
        return Ok(None);
    };

    if !user.can(CommitteePolicy::view, &committee).await? {
        return Ok(None);
    }

    actions::committees::detail(committee, user).await.map(Some)
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewCommittee>) -> laravel::Result<Redirect> {
    let Some(committee) = actions::committees::create(&user, input).await? else {
        invalid!(name => "duplicate");
    };

    Ok(redirect!(index).with_query([("view", "all".to_owned()), ("panel", committee.id.to_string())]))
}

pub async fn update(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<EditCommittee>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::update, &committee).await?;

    answer(actions::committees::update(&user, &committee, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<DeleteCommittee>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::delete, &committee).await?;

    super::people::saved(actions::committees::delete(&user, &committee, input.revision, input.op).await?)
}

pub fn answer(write: Write) -> laravel::Result<Redirect> {
    match write {
        Write::Done => Ok(Redirect::back()),
        Write::Stale => invalid!(revision => "conflict"),
        Write::NameTaken => invalid!(name => "duplicate"),
    }
}
