use http::{HeaderName, HeaderValue};
use laravel::http::{Response, StatusCode, header};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::json;
use url::Url;

use crate::actions::oauth::grants::{build_callback_url, consume_pending, eligible_scopes};
use crate::actions::oauth::{self, AuthorizeParams, AuthorizeValidation, generate_secret};
use crate::actions::setup;
use crate::config::mcp::{Mcp, McpDomain, SCOPE_OFFLINE_ACCESS, SCOPE_READ};
use crate::models::User;
use crate::support::locale::Locale;

const SESSION_BINDING_KEY: &str = "oauth.consent_binding";

#[laravel::input]
#[validate(authenticated)]
pub struct ConsentDecision {
    #[validate(required, one_of(["approve", "deny"]))]
    pub decision: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub domains: Vec<String>,
}

/// Validates an incoming OAuth 2.1 authorization request (`GET /oauth/authorize`), persists it
/// server-side under a single-use handle bound to this browser session, and redirects to the
/// authenticated consent route (`/oauth/consent/{handle}`).
pub async fn show(request: Request) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    if !setup::is_complete().await? {
        return Ok(local_oauth_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Workspace setup must be completed before connecting remote clients.",
        ));
    }

    let parsed = parse_authorize_query(&request.full_url())?;
    match oauth::validate_authorize_request(&cfg, &parsed).await? {
        AuthorizeValidation::LocalError(message) => Ok(local_oauth_error(StatusCode::BAD_REQUEST, message)),
        AuthorizeValidation::RedirectError {
            redirect_uri,
            error,
            error_description,
            state,
        } => {
            let mut pairs = vec![("error", error), ("error_description", error_description)];
            if let Some(state_val) = state.as_deref() {
                pairs.push(("state", state_val));
            }
            let target = build_callback_url(&redirect_uri, &pairs)?;
            Ok(no_store_redirect(&target))
        }
        AuthorizeValidation::Ready {
            client,
            redirect_uri,
            resource,
            code_challenge,
            requested_scopes,
            state,
        } => {
            let session = request.session()?;
            let binding = match session.get::<String>(SESSION_BINDING_KEY) {
                Some(existing) if !existing.is_empty() => existing,
                _ => {
                    let fresh = generate_secret("sb_")?;
                    session.put(SESSION_BINDING_KEY, &fresh);
                    fresh
                }
            };

            let pending = oauth::store_pending(
                &client,
                redirect_uri,
                resource,
                code_challenge,
                requested_scopes,
                state,
                binding,
            )
            .await?;

            let target = route!(consent, &pending.handle)?;
            Ok(no_store_redirect(&target))
        }
    }
}

/// Authenticated browser consent page (`GET /oauth/consent/{handle}`).
pub async fn consent(
    user: Authenticated<User>,
    Params(handle): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    let Some(pending) = oauth::get_pending(&handle).await? else {
        return Ok(local_oauth_error(
            StatusCode::GONE,
            "This authorization request has expired or was already used.",
        ));
    };

    let session_binding = request.session()?.get::<String>(SESSION_BINDING_KEY);
    if session_binding.as_deref() != Some(pending.session_binding.as_str()) {
        return Ok(local_oauth_error(
            StatusCode::BAD_REQUEST,
            "Authorization session mismatch. Start the connection again from your client.",
        ));
    }

    let eligible = eligible_scopes(&cfg, &user, &pending.requested_scopes);
    let default_selected_scopes: Vec<String> = eligible
        .iter()
        .filter(|scope| matches!(scope.as_str(), SCOPE_READ | SCOPE_OFFLINE_ACCESS))
        .cloned()
        .collect();
    let available_domains: Vec<&'static str> = cfg.enabled_domains.iter().map(|d| d.as_str()).collect();

    let page = inertia::render(
        "oauth/Authorize",
        props! {
            handle => pending.handle,
            client => json!({
                "name": pending.client_name,
                "type": pending.client_type,
                "redirect_uri": pending.redirect_uri,
                "unverified": true,
            }),
            resource => pending.resource,
            requested_scopes => pending.requested_scopes,
            eligible_scopes => eligible,
            default_selected_scopes => default_selected_scopes,
            available_domains => available_domains,
            expires_at => pending.expires_at,
            messages => Locale::of(&request).messages(&["common", "mcp", "account", "errors"]),
        },
    );

    Ok(with_sensitive_page_headers(page.into_response()))
}

/// Processes the user's CSRF-protected consent allow/deny submission (`POST /oauth/consent/{handle}`).
pub async fn decide(
    user: Authenticated<User>,
    Params(handle): Params<String>,
    input: laravel::validation::ValidRequest<ConsentDecision>,
) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    let session_binding = input.request().session()?.get::<String>(SESSION_BINDING_KEY);
    let Some(pending) = consume_pending(&handle, session_binding.as_deref()).await? else {
        return Ok(local_oauth_error(
            StatusCode::GONE,
            "This authorization request has expired or was already used.",
        ));
    };

    if input.decision == "deny" {
        let mut pairs = vec![
            ("error", "access_denied"),
            ("error_description", "The user denied the authorization request."),
        ];
        if let Some(state_val) = pending.state.as_deref() {
            pairs.push(("state", state_val));
        }
        let target = build_callback_url(&pending.redirect_uri, &pairs)?;
        return Ok(external_redirect(input.request(), &target));
    }

    let selected_domains: Vec<McpDomain> = input.domains.iter().filter_map(|name| McpDomain::parse(name)).collect();

    match oauth::approve_consent(&cfg, &user, &pending, &input.scopes, &selected_domains).await? {
        Ok((_grant, code)) => {
            let mut pairs = vec![("code", code.as_str())];
            if let Some(state_val) = pending.state.as_deref() {
                pairs.push(("state", state_val));
            }
            let target = build_callback_url(&pending.redirect_uri, &pairs)?;
            Ok(external_redirect(input.request(), &target))
        }
        Err(reason) => {
            let mut pairs = vec![("error", "access_denied"), ("error_description", reason)];
            if let Some(state_val) = pending.state.as_deref() {
                pairs.push(("state", state_val));
            }
            let target = build_callback_url(&pending.redirect_uri, &pairs)?;
            Ok(external_redirect(input.request(), &target))
        }
    }
}

fn parse_authorize_query(full_url: &str) -> laravel::Result<AuthorizeParams> {
    let url = Url::parse(full_url)
        .or_else(|_| Url::parse(&format!("https://enan.invalid{full_url}")))
        .map_err(|_| laravel::Error::msg("Invalid request URL"))?;
    let mut client_id = String::new();
    let mut redirect_uri = String::new();
    let mut response_type = String::new();
    let mut code_challenge = String::new();
    let mut code_challenge_method = String::new();
    let mut resources = Vec::new();
    let mut scope = None;
    let mut state = None;

    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "client_id" => client_id = value.into_owned(),
            "redirect_uri" => redirect_uri = value.into_owned(),
            "response_type" => response_type = value.into_owned(),
            "code_challenge" => code_challenge = value.into_owned(),
            "code_challenge_method" => code_challenge_method = value.into_owned(),
            "resource" => resources.push(value.into_owned()),
            "scope" => scope = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            _ => {}
        }
    }

    Ok(AuthorizeParams {
        client_id,
        redirect_uri,
        response_type,
        code_challenge,
        code_challenge_method,
        resources,
        scope,
        state,
    })
}

fn external_redirect(request: &Request, url: &str) -> Response {
    let response = if request.header("x-inertia").is_some() {
        inertia::location(url).into_response()
    } else {
        Redirect::to(url).into_response()
    };
    with_sensitive_page_headers(response)
}

fn no_store_redirect(url: &str) -> Response {
    let mut response = Redirect::to(url).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn with_sensitive_page_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static("frame-ancestors 'none'"),
    );
    response
}

pub fn local_oauth_error(status: StatusCode, message: &str) -> Response {
    with_sensitive_page_headers(
        (
            status,
            [(header::CONTENT_TYPE, "application/json")],
            json!({
                "error": "invalid_request",
                "error_description": message,
            })
            .to_string(),
        )
            .into_response(),
    )
}
