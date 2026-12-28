use std::fmt;

use laravel::auth::TwoFactor;
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};
use serde_json::json;

use crate::actions::{self, audit, sign_in_methods};
use crate::config::services::Operations;
use crate::models::User;
use crate::support::locale::Locale;

pub(super) const REVEAL_CODES_FLASH: &str = "two_factor_reveal_codes";

#[derive(Debug)]
struct DisableCodeVerified;

impl fmt::Display for DisableCodeVerified {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("two-factor disable code verified")
    }
}

impl std::error::Error for DisableCodeVerified {}

pub(crate) fn enrollment_enabled() -> bool {
    laravel::config().section::<Operations>().two_factor_enrollment
}

pub(crate) async fn can_enroll() -> laravel::Result<bool> {
    Ok(enrollment_enabled() && sign_in_methods::is_enabled("password").await?)
}

#[laravel::input]
#[validate(authenticated)]
pub struct DisableTwoFactor {
    #[serde(default)]
    code: Option<Password>,
}

pub async fn show(user: Authenticated<User>, two_factor: TwoFactor<User>, request: Request) -> laravel::Result<Page> {
    let enrollable = can_enroll().await?;
    if !enrollable && !user.has_two_factor() {
        laravel::abort!(404);
    }

    let setup = match two_factor.pending()? {
        Some(pending) if enrollable && !user.has_two_factor() => Some(json!({
            "qr_code_svg": pending.qr_code_svg()?,
            "secret": pending.secret(),
        })),
        _ => None,
    };

    let reveal = request
        .session()
        .ok()
        .and_then(|session| session.get::<bool>(REVEAL_CODES_FLASH))
        .unwrap_or(false);

    let (recovery_codes, recovery_codes_remaining) = match &user.two_factor {
        Some(credentials) => (
            reveal.then(|| credentials.recovery_codes().to_vec()),
            Some(credentials.recovery_codes().len()),
        ),
        None => (None, None),
    };

    Ok(inertia::render(
        "account/TwoFactor",
        props! {
            enabled => user.has_two_factor(),
            can_enroll => enrollable,
            connector => actions::oauth::enabled().await?,
            setup => setup,
            recovery_codes => recovery_codes,
            recovery_codes_remaining => recovery_codes_remaining,
            messages => Locale::of(&request).messages(&["common", "account", "auth", "mcp", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, two_factor: TwoFactor<User>) -> laravel::Result<Redirect> {
    if !can_enroll().await? {
        laravel::abort!(404);
    }

    if !user.has_two_factor() {
        two_factor.enable().await?;
    }

    Ok(Redirect::back())
}

pub async fn destroy(
    user: Authenticated<User>,
    two_factor: TwoFactor<User>,
    inertia: Inertia,
    Valid(input): Valid<DisableTwoFactor>,
) -> laravel::Result<Redirect> {
    let was_enabled = user.has_two_factor();
    if !was_enabled && !enrollment_enabled() {
        laravel::abort!(404);
    }

    if was_enabled {
        let Some(code) = input.code.as_ref().filter(|value| !value.as_str().trim().is_empty()) else {
            invalid!(code => "code_wrong");
        };

        // Invalid attempts commit so database-backed rate-limit hits persist; valid attempts roll
        // back `verify()`'s DB write so `disable()` runs against the cached user without a fake `LoggedIn`.
        let outcome = db::transaction(async |_| -> laravel::Result<Option<laravel::Error>> {
            match two_factor.verify(&user, code).await {
                Ok(_) => Err(DisableCodeVerified.into()),
                Err(error) => Ok(Some(error)),
            }
        })
        .await;

        match outcome {
            Err(error) if error.is::<DisableCodeVerified>() => {}
            Ok(Some(error)) if error.status() == 429 && error.is::<InvalidInput>() => {
                return Err(laravel::Error::new(
                    429,
                    InvalidInput::new().with("code", "rate_limited"),
                ));
            }
            Ok(Some(error)) if error.is::<InvalidInput>() => invalid!(code => "code_wrong"),
            Ok(Some(error)) | Err(error) => return Err(error),
            Ok(None) => {}
        }
    }

    two_factor.disable().await?;

    if was_enabled {
        audit::record_change(Some(&user), "user.two_factor_disabled", user.id, json!({})).await?;
    }

    inertia.clear_history();

    Ok(Redirect::back())
}
