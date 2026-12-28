use laravel::auth::{Auth, TwoFactor, TwoFactorRequired};
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidRequest, invalid};
use serde::{Deserialize, Serialize};

use crate::actions::sign_in_methods;
use crate::http::handlers::{home, sessions};
use crate::models::User;
use crate::support::locale::sign_in_messages;

const PENDING_SIGN_IN_KEY: &str = "auth.pending_sign_in";
const FRAMEWORK_CHALLENGE_KEY: &str = "auth.two_factor_challenge";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingSignIn {
    user_id: Uuid,
    method: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct TwoFactorChallenge {
    #[validate(required)]
    code: Password,
}

fn rate_limited() -> laravel::Error {
    laravel::Error::new(429, InvalidInput::new().with("code", "rate_limited"))
}

fn clear_pending(request: &Request) {
    if let Ok(session) = request.session() {
        session.forget(PENDING_SIGN_IN_KEY);
        session.forget(FRAMEWORK_CHALLENGE_KEY);
    }
}

/// Completes sign-in immediately for unenrolled users (recording `session.signed_in` once),
/// or initiates a two-factor challenge for enrolled users without recording success yet.
pub(super) async fn complete_or_challenge(
    auth: &Auth<User>,
    request: &Request,
    user: &User,
    method: &'static str,
) -> laravel::Result<()> {
    match auth.login(user).with_two_factor().await {
        Ok(()) => {
            if let Ok(session) = request.session() {
                session.forget(PENDING_SIGN_IN_KEY);
            }
            sign_in_methods::record(user, method).await?;
            Ok(())
        }
        Err(error) if error.is::<TwoFactorRequired>() => {
            if let Ok(session) = request.session() {
                session.put(
                    PENDING_SIGN_IN_KEY,
                    PendingSignIn {
                        user_id: user.id,
                        method: method.to_owned(),
                    },
                );
            }
            Err(error)
        }
        Err(error) => Err(error),
    }
}

async fn eligible_pending(two_factor: &TwoFactor<User>, request: &Request) -> laravel::Result<Option<(User, String)>> {
    let had_pending = request
        .session()
        .ok()
        .and_then(|session| session.get::<PendingSignIn>(PENDING_SIGN_IN_KEY))
        .is_some();

    let Some(user) = two_factor.challenged_user().await? else {
        if let Ok(session) = request.session() {
            session.forget(PENDING_SIGN_IN_KEY);
        }
        if had_pending {
            inertia::flash("status", "two-factor-expired")?;
        }
        return Ok(None);
    };

    let pending = request
        .session()
        .ok()
        .and_then(|session| session.get::<PendingSignIn>(PENDING_SIGN_IN_KEY));
    let Some(pending) = pending.filter(|pending| pending.user_id == user.id) else {
        clear_pending(request);
        if had_pending {
            inertia::flash("status", "two-factor-expired")?;
        }
        return Ok(None);
    };

    if !user.is_active || !sign_in_methods::is_enabled(&pending.method).await? {
        clear_pending(request);
        inertia::flash("status", "two-factor-expired")?;
        return Ok(None);
    }

    Ok(Some((user, pending.method)))
}

#[laravel::auth::page(two_factor_challenge)]
pub async fn create(two_factor: TwoFactor<User>, request: Request) -> laravel::Result<Response> {
    if eligible_pending(&two_factor, &request).await?.is_none() {
        return Ok(redirect!(sessions::create).into_response());
    }

    Ok(inertia::render(
        "auth/TwoFactorChallenge",
        props! {
            messages => sign_in_messages(&request),
        },
    )
    .into_response())
}

pub async fn store(two_factor: TwoFactor<User>, input: ValidRequest<TwoFactorChallenge>) -> laravel::Result<Response> {
    let request = input.request();
    let Some((_pending_user, method)) = eligible_pending(&two_factor, request).await? else {
        if request.expects_json() {
            return Err(laravel::abort(401));
        }
        return Ok(redirect!(sessions::create).into_response());
    };

    let user = match two_factor.challenge(&input.code).await {
        Ok(user) => user,
        Err(error) if error.status() == 429 && error.is::<InvalidInput>() => return Err(rate_limited()),
        Err(error) if error.is::<InvalidInput>() => invalid!(code => "code_wrong"),
        Err(error) => return Err(error),
    };

    if let Ok(session) = request.session() {
        session.forget(PENDING_SIGN_IN_KEY);
    }
    sign_in_methods::record(&user, &method).await?;

    if request.expects_json() {
        return Ok(Json(serde_json::json!({ "authenticated": true })).into_response());
    }

    Ok(Redirect::intended(home::show, ()).into_response())
}
