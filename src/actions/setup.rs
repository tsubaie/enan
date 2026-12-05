use laravel::hash::{self, Password};
use laravel::model::{create, update};
use laravel::time::ToSpan;
use laravel::{db, str};
use serde_json::json;

use crate::actions::{audit, settings};
use crate::models::{Person, Role, User, WorkspaceSetup};
use crate::support::digest::sha256;
use crate::support::locale::Locale;
use crate::support::people::search_text;

/// ADMIN-B01: how long the same submission may be sent again and get the same answer.
const REPLAY_MINUTES: i64 = 15;

#[laravel::input]
#[validate(anyone)]
pub struct Setup {
    #[validate(required, max_length(128))]
    pub setup_token: String,
    #[validate(required, max_length(200))]
    pub name: String,
    #[validate(required, max_length(200))]
    pub workspace_name: String,
    #[validate(required, max_length(64))]
    pub timezone: String,
    pub locale: Locale,
    #[validate(max_length(200))]
    pub principal_name: Option<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(320))]
    pub email: String,
    #[validate(required, min_length(12), max_length(256))]
    pub password: Password,
}

/// ADMIN-B01: a workspace is set up once it has anyone in it, however they came to be there.
pub async fn is_complete() -> laravel::Result<bool> {
    User::query().exists().await
}

/// ADMIN-B01: the setup token is made when the setup page is first asked for, written once to the
/// server's log, and kept only as its hash.
pub async fn announce_token() -> laravel::Result<()> {
    db::transaction(async |_| {
        if is_complete().await? || WorkspaceSetup::query().exists().await? {
            return Ok(());
        }

        let token = str::random(40);

        create!(WorkspaceSetup {
            token_hash: sha256(&token),
        })
        .await?;
        // The one deliberate place a credential is logged: it is how the operator proves they hold the server.
        tracing::info!("SETUP_TOKEN={token}");

        Ok(())
    })
    .await
}

/// ADMIN-B01: makes the first administrator, the workspace's name, language and time zone, and the
/// principal. `Err` is the word the page shows.
pub async fn complete(input: &Setup) -> laravel::Result<Result<User, &'static str>> {
    if !crate::support::settings::is_timezone(&input.timezone) {
        return Ok(Err("timezone_invalid"));
    }

    db::transaction(async |_| {
        let Some(mut setup) = WorkspaceSetup::query().first().await? else {
            return Ok(Err("already_set_up"));
        };
        let token_matches = setup.token_hash.as_deref() == Some(sha256(&input.setup_token).as_str());

        if is_complete().await? {
            // The same submission again inside the window answers as it did, and makes nothing.
            let recent = setup
                .completed_at
                .is_some_and(|at| at > (laravel::now() - REPLAY_MINUTES.minutes()).timestamp());

            if recent
                && token_matches
                && let Some(user) = User::first_where(User::email.eq(&input.email)).await?
                && hash::check(&input.password, &user.password).await
            {
                return Ok(Ok(user));
            }

            return Ok(Err("already_set_up"));
        }
        if !token_matches {
            return Ok(Err("setup_token_wrong"));
        }

        let user = create!(User {
            name: &input.name,
            email: &input.email,
            role: Role::Admin,
            password: &input.password,
            email_verified_at: laravel::now(),
        })
        .await?;
        audit::record_change(
            Some(&user),
            "user.created",
            user.id,
            json!({ "name": user.name, "email": user.email, "role": user.role }),
        )
        .await?;

        // The principal is the administrator themselves unless another name was given.
        let principal_name = input.principal_name.as_deref().unwrap_or(&input.name);
        let principal = create!(Person {
            full_name: principal_name,
            search_text: search_text(principal_name, [None; 4]),
            user_id: input.principal_name.is_none().then_some(user.id),
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;

        for (key, value) in [
            ("workspace.name", json!(input.workspace_name)),
            ("workspace.default_locale", json!(input.locale.code())),
            ("workspace.timezone", json!(input.timezone)),
            ("workspace.principal_person_id", json!(principal.id)),
        ] {
            settings::write(Some(&user), key, &value).await?;
        }

        update!(setup {
            completed_at: laravel::now()
        })
        .await?;

        Ok(Ok(user))
    })
    .await
}
