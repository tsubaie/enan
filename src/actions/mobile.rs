use laravel::auth::{NewAccessToken, PersonalAccessToken};
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::model::create;
use laravel::str;
use laravel::time::Timestamp;
use laravel::{context, time::ToSpan};
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::{audit, oauth, sign_in_methods, users};
use crate::models::{AppSignInCode, User};
use crate::support::digest::sha256;
use crate::support::json_schema::Moment;
use crate::support::names::shown_name;

/// MOBILE-B03: what a token needs to call the API, so one made for another purpose does not open it.
pub const SCOPE: &str = "mobile";
/// MOBILE-B08: the only address the browser returns to. Every installation has its own domain, so it is the app's own scheme.
pub const CALLBACK: &str = "enan://sign-in";
/// MOBILE-B12: how the audit log names the app.
pub const APP: &str = "Enan mobile";

const CODE_SECONDS: i64 = 60;
/// MOBILE-B14: a phone nobody uses for this long is signed out.
const IDLE_DAYS: i64 = 90;

/// MOBILE-B09: the member said yes in the browser. The app has a minute to exchange the code. `None` when their
/// password changed since this request came in: what ended their devices then must not miss this one.
pub async fn approve(user: &User, code_challenge: &str) -> laravel::Result<Option<String>> {
    db::transaction(async |_| {
        if !users::lock_unchanged(user).await? {
            return Ok(None);
        }
        let code = str::random(64);

        create!(AppSignInCode {
            user_id: user.id,
            digest: sha256(&code),
            code_challenge: code_challenge,
            expires_at: laravel::now().timestamp() + CODE_SECONDS.seconds(),
        })
        .await?;

        Ok(Some(code))
    })
    .await
}

/// MOBILE-B09, B10: a token for a fresh code and the verifier behind its challenge. Any use spends the code, a wrong one too.
pub async fn exchange(code: &Password, verifier: &Password, device: &str) -> laravel::Result<Option<NewAccessToken>> {
    db::transaction(async |_| {
        let Some(issued) = AppSignInCode::first_where(AppSignInCode::digest.eq(sha256(code.as_str()))).await? else {
            return Ok(None);
        };
        // The member is locked before the code is spent, so a password reset or a deactivation at the
        // same moment comes wholly before the new token or wholly after it, and then ends it.
        let Some(user) = User::query()
            .filter(User::id.eq(issued.user_id) & User::is_active.eq(true))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(None);
        };
        let spent = AppSignInCode::query()
            .filter(AppSignInCode::id.eq(issued.id))
            .delete()
            .await?;

        if spent == 0
            || issued.expires_at <= laravel::now().timestamp()
            || issued.code_challenge != oauth::challenge_of(verifier.as_str())
        {
            return Ok(None);
        }

        let token = PersonalAccessToken::create(&user, shown_name(device, "Phone"))
            .scopes([SCOPE])
            .await?;
        context::add_hidden(audit::VIA, APP.to_owned());
        sign_in_methods::record(&user, "app").await?;

        Ok(Some(token))
    })
    .await
}

/// MOBILE-B13: a phone the member is signed in on.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Phone {
    pub id: i64,
    pub name: String,
    #[schemars(with = "Option<Moment>")]
    pub last_used_at: Option<Timestamp>,
    #[schemars(with = "Moment")]
    pub signed_in_at: Timestamp,
    pub current: bool,
}

pub async fn phones(user: &User, current: Option<i64>) -> laravel::Result<Vec<Phone>> {
    let mut phones: Vec<Phone> = PersonalAccessToken::of(user)
        .await?
        .into_iter()
        .map(|token| Phone {
            current: current == Some(token.id),
            id: token.id,
            name: token.name,
            last_used_at: token.last_used_at,
            signed_in_at: token.created_at,
        })
        .collect();
    phones.sort_by_key(|phone| std::cmp::Reverse(phone.last_used_at.unwrap_or(phone.signed_in_at)));

    Ok(phones)
}

/// MOBILE-B13: `false` when the member has no such phone.
pub async fn end(user: &User, id: i64) -> laravel::Result<bool> {
    let Some(token) = PersonalAccessToken::find(user, id).await? else {
        return Ok(false);
    };
    token.revoke().await?;

    Ok(true)
}

/// MOBILE-B11: the framework keeps tokens through a new password, so Enan ends them. A code on its way goes too.
pub async fn end_all(user: &User) -> laravel::Result<u64> {
    db::transaction(async |_| {
        end_codes(user).await?;

        PersonalAccessToken::revoke_all(user).await
    })
    .await
}

/// MOBILE-B11: every phone but the one that asks.
pub async fn end_others(user: &User, current: i64) -> laravel::Result<()> {
    db::transaction(async |_| {
        end_codes(user).await?;

        for token in PersonalAccessToken::of(user).await? {
            if token.id != current {
                token.revoke().await?;
            }
        }

        Ok(())
    })
    .await
}

/// Waits for an exchange that holds the member, so its token is there to be ended.
async fn end_codes(user: &User) -> laravel::Result<()> {
    User::query()
        .filter(User::id.eq(user.id))
        .lock_for_update()
        .first()
        .await?;
    AppSignInCode::query()
        .filter(AppSignInCode::user_id.eq(user.id))
        .delete()
        .await?;

    Ok(())
}

/// MOBILE-B14: the nightly clean-up. The framework's own command only knows tokens with an end date.
pub async fn prune_idle() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let idle_since = now - (IDLE_DAYS * 24).hours();

    AppSignInCode::query()
        .filter(AppSignInCode::expires_at.lt(now))
        .delete()
        .await?;
    db::table("personal_access_tokens")
        .filter(col("last_used_at").lt(idle_since) | (col("last_used_at").is_null() & col("created_at").lt(idle_since)))
        .delete()
        .await?;

    Ok(())
}
