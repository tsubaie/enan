use laravel::auth::Auth;
use laravel::http::StatusCode;
use laravel::inertia::{self, Inertia, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use super::oauth_consents::answer;
use crate::actions::mobile::{self, CALLBACK};
use crate::actions::oauth;
use crate::models::User;
use crate::support::locale::sign_in_messages;

/// This browser was signed out when the app opened it (MOBILE-B10).
const STARTED: &str = "app.sign_in";

#[laravel::query]
pub struct Authorization {
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    redirect_uri: Option<String>,
    state: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required, one_of(["continue", "switch", "cancel"]))]
    decision: String,
    /// Who the page named, so that a sign-in in another tab is asked about first.
    member: Uuid,
    #[validate(required, max_length(100))]
    code_challenge: String,
    #[validate(required, max_length(500))]
    state: String,
}

/// MOBILE-B07: asks the signed-in member whether the app on this phone may continue as them.
pub async fn show(
    user: Authenticated<User>,
    Query(asked): Query<Authorization>,
    request: Request,
) -> laravel::Result<Response> {
    // MOBILE-B08: a request the app did not make as it should is told here, never sent anywhere.
    let known =
        asked.code_challenge_method.as_deref() == Some("S256") && asked.redirect_uri.as_deref() == Some(CALLBACK);
    let (true, Some(code_challenge), Some(state)) = (known, asked.code_challenge, asked.state) else {
        return Ok(refused(&request));
    };
    if !oauth::is_challenge(&code_challenge) || state.is_empty() || state.len() > 500 {
        return Ok(refused(&request));
    }

    let shown = json!({
        "member": user.id,
        "name": user.name,
        "email": user.email,
        "code_challenge": code_challenge,
        "state": state,
    });

    Ok(page(&request, shown).into_response())
}

pub async fn store(
    auth: Auth<User>,
    user: Authenticated<User>,
    inertia: Inertia,
    input: ValidRequest<Decision>,
) -> laravel::Result<Response> {
    let request = input.request();
    if !oauth::is_challenge(&input.code_challenge) {
        return Ok(refused(request));
    }
    let again = address(&input.code_challenge, &input.state)?;

    if input.decision == "switch" {
        auth.logout_current_device().await?;
        inertia.clear_history();

        return Ok(inertia::location(again)?.into_response());
    }
    if input.member != user.id {
        return Ok(inertia::location(again)?.into_response());
    }

    let code;
    let outcome = if input.decision == "continue" {
        let Some(approved) = mobile::approve(&user, &input.code_challenge).await? else {
            return Ok(inertia::location(again)?.into_response());
        };
        code = approved;
        ("code", code.as_str())
    } else {
        ("error", "access_denied")
    };

    // MOBILE-B10: signing out of the app must not leave this browser signed in behind it.
    if request.session()?.get::<bool>(STARTED) == Some(true) {
        auth.logout_current_device().await?;
        inertia.clear_history();
    }

    answer(request, CALLBACK, outcome, Some(&input.state))
}

/// Kept until the member answers, however many times they close the page and start again.
pub fn note_started(request: &Request) -> laravel::Result<()> {
    request.session()?.put(STARTED, true);

    Ok(())
}

fn address(code_challenge: &str, state: &str) -> laravel::Result<String> {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("redirect_uri", CALLBACK)
        .append_pair("state", state)
        .finish();

    Ok(format!("{}?{query}", route!(show)?))
}

fn refused(request: &Request) -> Response {
    (StatusCode::BAD_REQUEST, page(request, Value::Null)).into_response()
}

/// `asked` is null when there is nothing to answer: the page then says to start again from the app.
fn page(request: &Request, asked: Value) -> inertia::Page {
    inertia::render(
        "app/Authorize",
        props! { asked => asked, messages => sign_in_messages(request) },
    )
}
