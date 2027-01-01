use laravel::context;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::models::{Person, User, UserPolicy};
use crate::support::json_schema::Day;
use crate::support::settings::{AI_ASSISTANT_CHAT_ENABLED, AI_ENABLED, NAME};
use crate::support::tasks::{END_OF_DAY_HOUR, timezone, today};

#[derive(Serialize, JsonSchema)]
pub struct Me {
    id: Uuid,
    name: String,
    email: String,
    person: Option<LinkedPerson>,
    can: Abilities,
    features: Features,
    workspace: MyWorkspace,
}

#[derive(Serialize, JsonSchema)]
struct LinkedPerson {
    id: Uuid,
    name: String,
}

#[derive(Serialize, JsonSchema)]
struct Abilities {
    see_all: bool,
    administer: bool,
}

#[derive(Serialize, JsonSchema)]
struct Features {
    ai: bool,
    assistant: bool,
}

/// With these a phone without a connection can tell what is due today and what is late.
#[derive(Serialize, JsonSchema)]
struct MyWorkspace {
    name: String,
    timezone: String,
    #[schemars(with = "Day")]
    today: Date,
    /// TASKS-B03: from this hour on, what is due today is late.
    day_ends_at: i8,
}

/// MOBILE-B15: who is signed in, and what the app may offer them.
pub async fn show(user: Authenticated<User>) -> laravel::Result<Json<Me>> {
    let person = match user.linked_person_id().await? {
        Some(id) => Person::find(id).await?,
        None => None,
    };
    let on = |key: &str| context::get_hidden::<bool>(key).unwrap_or(false);
    let ai = on(AI_ENABLED);

    Ok(Json(Me {
        id: user.id,
        name: user.name.clone(),
        email: user.email.clone(),
        person: person.map(|person| LinkedPerson {
            id: person.id,
            name: person.name().to_owned(),
        }),
        can: Abilities {
            see_all: user.sees_all(),
            administer: user.can(UserPolicy::view_any, ()).await?,
        },
        features: Features {
            ai,
            assistant: ai && on(AI_ASSISTANT_CHAT_ENABLED),
        },
        workspace: MyWorkspace {
            name: context::get_hidden::<String>(NAME).unwrap_or_else(|| laravel::config().app.name.clone()),
            timezone: timezone(),
            today: today()?,
            day_ends_at: END_OF_DAY_HOUR,
        },
    }))
}
