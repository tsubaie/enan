use laravel::db;
use laravel::hash::Password;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::{audit, settings};
use crate::models::{LoginSession, Person, User};
use crate::support::settings::USER_KEYS;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAccount {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(200))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangeEmail {
    #[transform(lowercase)]
    #[validate(required, email, max_length(320))]
    pub email: String,
    #[validate(required)]
    pub current: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required)]
    pub current: Password,
    #[validate(required, min_length(12), max_length(256))]
    pub password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SetPreference {
    #[validate(required, max_length(64))]
    pub key: String,
    /// Empty for "use the workspace default" (ACCT-I03).
    pub value: Option<String>,
}

/// ACCT-B05: the person this member is in the directory: shown, not edited.
#[derive(Debug, Serialize)]
pub struct LinkedPerson {
    pub id: Uuid,
    pub name: String,
    pub organization: Option<String>,
    pub role_title: Option<String>,
}

/// ACCT-B03: a browser the member is signed in from.
#[derive(Debug, Serialize)]
pub struct SessionRow {
    pub id: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub last_activity: Timestamp,
    pub current: bool,
}

/// ACCT-B04: each preference with the member's own value (`None` while the workspace's applies)
/// and the workspace's value it falls back to.
#[derive(Debug, Serialize)]
pub struct Preference {
    pub key: &'static str,
    pub value: Option<Value>,
    pub workspace: Value,
}

pub async fn person(user: &User) -> laravel::Result<Option<LinkedPerson>> {
    Ok(Person::first_where(Person::live() & Person::user_id.eq(user.id))
        .await?
        .map(|person| LinkedPerson {
            id: person.id,
            name: person.name().to_owned(),
            organization: person.organization,
            role_title: person.role_title,
        }))
}

/// shortcut: sessions are listed only where the server keeps them in the database (SESSION_DRIVER=database, the default); another store shows none.
pub async fn sessions(user: &User, current: &str) -> laravel::Result<Vec<SessionRow>> {
    Ok(LoginSession::query()
        .filter(LoginSession::user_id.eq(user.id))
        .order_by(LoginSession::last_activity.desc())
        .get()
        .await?
        .into_iter()
        .map(|session| SessionRow {
            current: session.id == current,
            id: session.id,
            ip_address: session.ip_address,
            user_agent: session.user_agent,
            last_activity: session.last_activity,
        })
        .collect())
}

pub async fn preferences(user: &User) -> laravel::Result<Vec<Preference>> {
    let own = settings::preferences(user).await?;
    let mut rows = Vec::new();

    for key in USER_KEYS {
        rows.push(Preference {
            key,
            value: own
                .iter()
                .find(|(saved, _)| saved == key)
                .map(|(_, value)| value.clone()),
            workspace: workspace_value(key).await?,
        });
    }

    Ok(rows)
}

/// ACCT-I03: what a preference is while the member has not chosen.
pub async fn workspace_value(key: &str) -> laravel::Result<Value> {
    Ok(match key {
        "user.locale" => settings::get("workspace.default_locale").await?,
        "user.timezone" => settings::get("workspace.timezone").await?,
        "user.numerals" => {
            if settings::get("workspace.arabic_numerals").await? == json!(true) {
                json!("arabic")
            } else {
                json!("western")
            }
        }
        _ => json!("dark"),
    })
}

/// The member's value for a preference, or the workspace's.
pub async fn preference(user: &User, key: &str) -> laravel::Result<Value> {
    let own = settings::preferences(user).await?;

    match own.into_iter().find(|(saved, _)| saved == key) {
        Some((_, value)) => Ok(value),
        None => workspace_value(key).await,
    }
}

/// ACCT-B01: `false` when the account changed since the page loaded it.
pub async fn rename(user: &User, input: &UpdateAccount) -> laravel::Result<bool> {
    let saved = User::query()
        .filter(User::id.eq(user.id) & User::revision.eq(input.revision))
        .update()
        .name(&input.name)
        .increment(User::revision, 1)
        .await?;

    Ok(saved == 1)
}

/// ACCT-B01: `false` when another account holds the address. A changed email unlinks Google.
pub async fn change_email(user: &User, email: &str) -> laravel::Result<bool> {
    db::transaction(async |_| {
        if User::query()
            .filter(User::email.eq(email) & User::id.ne(user.id))
            .exists()
            .await?
        {
            return Ok(false);
        }

        let mut member = user.clone();

        update!(member {
            email: email,
            google_id: None::<String>,
        })
        .increment(User::revision, 1)
        .await?;
        audit::record_change(Some(user), "user.email_changed", user.id, json!({ "email": email })).await?;

        Ok(true)
    })
    .await
}

/// ACCT-B02: after the password changed, every other stored session goes; the count is of those.
pub async fn end_other_sessions(user: &User, current: &str) -> laravel::Result<u64> {
    LoginSession::query()
        .filter(LoginSession::user_id.eq(user.id) & LoginSession::id.ne(current))
        .delete()
        .await
}

/// ACCT-B03: ends one of the member's own sessions; never the one they are using.
pub async fn end_session(user: &User, id: &str, current: &str) -> laravel::Result<bool> {
    if id == current {
        return Ok(false);
    }

    let ended = LoginSession::query()
        .filter(LoginSession::user_id.eq(user.id) & LoginSession::id.eq(id))
        .delete()
        .await?;

    Ok(ended == 1)
}

pub async fn password_changed(user: &User) -> laravel::Result<()> {
    User::query()
        .filter(User::id.eq(user.id))
        .update()
        .password_changed_at(laravel::now())
        .await?;

    audit::record_change(Some(user), "user.password_changed", user.id, json!({})).await
}
