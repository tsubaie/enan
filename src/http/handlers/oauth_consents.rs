use laravel::http::StatusCode;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::str::{self, Uuid};
use serde_json::{Value, json};

use crate::actions::oauth::{self, Consent};
use crate::config::mcp;
use crate::models::User;
use crate::support::locale::Locale;

/// The session holds one question at a time; its handle keeps an answer from landing on another.
const ASKED: &str = "oauth.consent";

#[laravel::query]
pub struct Authorization {
    client_id: Option<Uuid>,
    redirect_uri: Option<String>,
    response_type: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    resource: Option<String>,
    scope: Option<String>,
    state: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required)]
    handle: String,
    #[validate(required, one_of(["allow", "read", "deny"]))]
    decision: String,
}

/// MCP-B05: asks the signed-in member whether this app may read what they can.
pub async fn show(
    _user: Authenticated<User>,
    Query(asked): Query<Authorization>,
    request: Request,
) -> laravel::Result<Response> {
    let client = match (asked.client_id, asked.redirect_uri.as_deref()) {
        (Some(id), Some(redirect_uri)) => oauth::client_at(id, redirect_uri).await?,
        _ => None,
    };
    // An unknown app or address is told to the member, never sent anywhere.
    let (Some(client), Some(redirect_uri)) = (client, asked.redirect_uri) else {
        return Ok((StatusCode::BAD_REQUEST, page(&request, Value::Null)).into_response());
    };
    let scopes = oauth::scopes(asked.scope.as_deref()).await?;
    let challenge = asked.code_challenge.filter(|challenge| oauth::is_challenge(challenge));

    let refused = if asked.response_type.as_deref() != Some("code") {
        Some("unsupported_response_type")
    } else if asked.code_challenge_method.as_deref() != Some("S256") || challenge.is_none() {
        Some("invalid_request")
    } else if asked.resource.is_some_and(|resource| resource != mcp::resource()) {
        Some("invalid_target")
    } else if !scopes.iter().any(|scope| scope == oauth::READ) {
        Some("invalid_scope")
    } else {
        None
    };
    if let Some(error) = refused {
        return answer(&request, &redirect_uri, ("error", error), asked.state.as_deref());
    }

    let consent = Consent {
        handle: str::random(40),
        client_id: client.id,
        redirect_uri,
        code_challenge: challenge.unwrap_or_default(),
        scopes,
        state: asked.state,
    };
    let shown = json!({
        "handle": consent.handle,
        "client": client.name,
        "destination": consent.redirect_uri,
        "can_write": consent.scopes.iter().any(|scope| scope == oauth::WRITE),
        "stays_connected": consent.scopes.iter().any(|scope| scope == oauth::OFFLINE),
    });
    request.session()?.put(ASKED, &consent);

    Ok(page(&request, shown).into_response())
}

pub async fn store(
    user: Authenticated<User>,
    input: laravel::validation::ValidRequest<Decision>,
) -> laravel::Result<Response> {
    let request = input.request();
    let session = request.session()?;
    let asked = session
        .get::<Consent>(ASKED)
        .filter(|consent| consent.handle == input.handle);
    let Some(mut consent) = asked else {
        return Ok((StatusCode::BAD_REQUEST, page(request, Value::Null)).into_response());
    };
    session.forget(ASKED);
    // The app may have been cleared away while the member was reading (MCP-B09).
    if oauth::client_at(consent.client_id, &consent.redirect_uri)
        .await?
        .is_none()
    {
        return Ok((StatusCode::BAD_REQUEST, page(request, Value::Null)).into_response());
    }

    let code;
    let outcome = if input.decision == "deny" {
        ("error", "access_denied")
    } else {
        // MCP-B20: the member may allow less than the app asked for, and read-only mode strips writes.
        if input.decision == "read" || !oauth::writable().await? {
            consent.scopes.retain(|scope| scope != oauth::WRITE);
        }
        code = oauth::approve(&user, &consent).await?;
        ("code", code.as_str())
    };

    answer(request, &consent.redirect_uri, outcome, consent.state.as_deref())
}

/// `consent` is null when there is nothing to ask: the page then says to start again from Claude.
fn page(request: &Request, consent: Value) -> inertia::Page {
    inertia::render(
        "oauth/Consent",
        props! {
            consent => consent,
            messages => Locale::of(request).messages(&["common", "mcp", "errors"]),
        },
    )
}

/// The registered addresses have no query of their own.
pub(super) fn answer(
    request: &Request,
    redirect_uri: &str,
    (name, value): (&str, &str),
    state: Option<&str>,
) -> laravel::Result<Response> {
    let mut query = form_urlencoded::Serializer::new(String::new());
    query.append_pair(name, value);
    if let Some(state) = state {
        query.append_pair("state", state);
    }
    let address = format!("{redirect_uri}?{}", query.finish());

    if request.header("x-inertia").is_some() {
        return Ok(inertia::location(address)?.into_response());
    }

    Ok(Redirect::to(address).into_response())
}
