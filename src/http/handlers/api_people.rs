use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::people::{PersonCounts, PersonDetail, PersonFilters, PersonRow};
use crate::models::{Person, PersonPolicy, User};
use crate::support::json_schema::{Day, Page};
use crate::support::people::PersonView;
use crate::support::tasks::today;

#[derive(Serialize, JsonSchema)]
pub struct People {
    #[schemars(with = "Day")]
    today: Date,
    view: PersonView,
    counts: PersonCounts,
    #[schemars(with = "Page<PersonRow>")]
    people: Paginator<PersonRow>,
}

/// MOBILE-B27.
pub async fn index(user: Authenticated<User>, Query(filters): Query<PersonFilters>) -> laravel::Result<Json<People>> {
    user.authorize(PersonPolicy::view_any, ()).await?;

    let query = filters.query(user.viewer_scope().await?);
    let (people, counts) = task::try_join!(actions::people::list(&query, None), actions::people::counts(&query))?;

    Ok(Json(People {
        today: today()?,
        view: query.view,
        counts,
        people,
    }))
}

pub async fn show(user: Authenticated<User>, person: Person) -> laravel::Result<Json<PersonDetail>> {
    Ok(Json(
        actions::people::open_record(&user, Some(person.id))
            .await?
            .or_abort(404)?,
    ))
}
