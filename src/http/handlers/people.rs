use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Serialize;

use crate::actions;
use crate::actions::people::{EditPerson, NewPerson, PersonFilters};
use crate::models::{Person, PersonPolicy, User};
use crate::support::locale::Locale;
use crate::support::people::PersonView;
use crate::support::tasks::today;

#[laravel::input]
#[validate(authorize(PersonPolicy::delete, route))]
pub struct DeletePerson {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

#[derive(Serialize)]
struct Applied {
    view: PersonView,
    q: Option<String>,
    tag: Option<String>,
    organization: Option<String>,
    default_view: PersonView,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<PersonFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(PersonPolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let query = filters.query(viewer);
    let applied = Applied {
        view: query.view,
        q: query.search.clone(),
        tag: query.tag.clone(),
        organization: query.organization.clone(),
        default_view: PersonView::default(),
    };
    let counted = query.clone();

    Ok(inertia::render(
        "people/Index",
        props! {
            people => inertia::scroll_with(async move || actions::people::list(&query, None).await),
            counts => inertia::lazy(async move || actions::people::counts(&counted).await),
            filters => applied,
            detail => inertia::lazy(async move || actions::people::open_record(&user, filters.panel).await),
            tags => inertia::lazy(actions::people::tags),
            mentionable => inertia::defer(actions::people::directory),
            organizations => inertia::lazy(actions::people::organizations),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "people", "tasks", "notes", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewPerson>) -> laravel::Result<Redirect> {
    let Some(person) = actions::people::create(&user, input).await? else {
        invalid!(full_name => "duplicate");
    };

    Ok(redirect!(index).with_query([("panel", person.id.to_string())]))
}

pub async fn update(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<EditPerson>,
) -> laravel::Result<Redirect> {
    saved(actions::people::update(&user, &person, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<DeletePerson>,
) -> laravel::Result<Redirect> {
    saved(actions::people::delete(&user, &person, input.revision, input.op).await?)
}

/// A write that found the record changed since the reader loaded it is a conflict on its revision.
pub fn saved(saved: bool) -> laravel::Result<Redirect> {
    if !saved {
        invalid!(revision => "conflict");
    }

    Ok(Redirect::back())
}
