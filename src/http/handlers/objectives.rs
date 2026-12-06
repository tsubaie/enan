use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::people::saved;
use crate::actions;
use crate::actions::objectives::{DeleteObjective, EditObjective, NewObjective};
use crate::models::{Objective, ObjectivePolicy, User};
use crate::support::locale::Locale;

pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(ObjectivePolicy::manage, ()).await?;

    Ok(inertia::render(
        "admin/Objectives",
        props! {
            objectives => actions::objectives::list().await?,
            settings => actions::settings::all().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "kpis", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewObjective>) -> laravel::Result<Redirect> {
    actions::objectives::create(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn update(
    user: Authenticated<User>,
    objective: Objective,
    Valid(input): Valid<EditObjective>,
) -> laravel::Result<Redirect> {
    saved(actions::objectives::update(&user, &objective, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    objective: Objective,
    Valid(input): Valid<DeleteObjective>,
) -> laravel::Result<Redirect> {
    saved(actions::objectives::delete(&user, &objective, input).await?)
}
