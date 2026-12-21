use laravel::context;
use laravel::http::{Next, Request, Response, StatusCode, header, middleware};
use laravel::prelude::*;
use url::Url;

use crate::actions::settings;
use crate::config::mcp::{Mcp, canonical_origin_string};
use crate::models::User;
use crate::support::settings::{ARABIC_NUMERALS, NAME, TASKS_VIEW, THEME, TIMEZONE, USER_NUMERALS, WALLPAPER};

/// Rejects MCP requests when MCP is disabled or when `Host` / `Origin` headers fail allowlist checks.
#[middleware]
pub async fn validate_mcp_origin_and_host(mut request: Request, next: Next) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    if let Some(host) = request.header("host") {
        let host = host.trim();
        let allowed = cfg
            .allowed_hosts
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(host));
        if !allowed {
            return Ok((
                StatusCode::FORBIDDEN,
                [(header::CACHE_CONTROL, "no-store")],
                "Forbidden host",
            )
                .into_response());
        }
    }

    // Absent Origin is permitted for non-browser authenticated clients (Claude.ai backend, Claude Code).
    // Any present Origin (including `null`) must match the explicit allowlist.
    if let Some(raw_origin) = request.header("origin") {
        let trimmed = raw_origin.trim();
        let ok = if trimmed.eq_ignore_ascii_case("null") || trimmed.is_empty() {
            false
        } else if let Ok(parsed) = Url::parse(trimmed) {
            let normalized = canonical_origin_string(&parsed);
            cfg.allowed_origins.iter().any(|allowed| allowed == &normalized)
        } else {
            false
        };

        if !ok {
            return Ok((
                StatusCode::FORBIDDEN,
                [(header::CACHE_CONTROL, "no-store")],
                "Forbidden origin",
            )
                .into_response());
        }
    }

    request.extensions_mut().insert(cfg);
    Ok(next.run(request).await)
}

/// Loads workspace settings (including timezone and default views) AFTER bearer authentication so
/// MCP actions observe the exact same request context as browser requests.
#[middleware]
pub async fn apply_mcp_workspace_settings(
    user: Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let keys = [TIMEZONE, NAME, WALLPAPER, TASKS_VIEW, ARABIC_NUMERALS];

    for (key, value) in settings::for_request(&keys, Some(&user)).await? {
        if !value.is_null()
            && let Some(key) = keys.iter().chain(&[THEME, USER_NUMERALS]).find(|known| **known == key)
        {
            context::add_hidden(key, value);
        }
    }

    Ok(next.run(request).await)
}
