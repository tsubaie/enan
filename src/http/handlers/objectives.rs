use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::Sometimes;

use super::people::saved;
use crate::actions;
use crate::models::{Objective, ObjectivePolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct NewObjective {
    #[validate(required, max_length(500))]
    pub name: String,
}

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct EditObjective {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub name: Sometimes<String>,
}

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct DeleteObjective {
    #[validate(required)]
    pub revision: i64,
}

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
    actions::objectives::create(&user, input.name).await?;

    Ok(Redirect::back())
}

pub async fn update(
    user: Authenticated<User>,
    objective: Objective,
    Valid(input): Valid<EditObjective>,
) -> laravel::Result<Redirect> {
    saved(
        actions::objectives::update(
            &user,
            &objective,
            input.revision,
            input.name.present().map(String::as_str),
        )
        .await?,
    )
}

pub async fn destroy(
    user: Authenticated<User>,
    objective: Objective,
    Valid(input): Valid<DeleteObjective>,
) -> laravel::Result<Redirect> {
    saved(actions::objectives::delete(&user, &objective, input.revision).await?)
}
