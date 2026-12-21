use std::collections::BTreeSet;

use laravel::config::Section;
use serde::{Deserialize, Serialize};
use url::Url;

pub const SCOPE_READ: &str = "enan.read";
pub const SCOPE_WRITE: &str = "enan.write";
pub const SCOPE_DELETE: &str = "enan.delete";
pub const SCOPE_ACCOUNT: &str = "enan.account";
pub const SCOPE_ADMIN_READ: &str = "enan.admin.read";
pub const SCOPE_ADMIN_WRITE: &str = "enan.admin.write";
pub const SCOPE_OFFLINE_ACCESS: &str = "offline_access";

pub const ALL_RESOURCE_SCOPES: &[&str] = &[
    SCOPE_READ,
    SCOPE_WRITE,
    SCOPE_DELETE,
    SCOPE_ACCOUNT,
    SCOPE_ADMIN_READ,
    SCOPE_ADMIN_WRITE,
];

pub const ALL_AUTHZ_SCOPES: &[&str] = &[
    SCOPE_READ,
    SCOPE_WRITE,
    SCOPE_DELETE,
    SCOPE_ACCOUNT,
    SCOPE_ADMIN_READ,
    SCOPE_ADMIN_WRITE,
    SCOPE_OFFLINE_ACCESS,
];

pub const DEFAULT_HOSTED_CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";

/// Logical workspace domains that a user or operator may allow or exclude for an MCP grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpDomain {
    Workspace,
    Tasks,
    Notes,
    Committees,
    Kpis,
    Objectives,
    People,
    Comments,
    Notifications,
    Account,
    Admin,
}

impl McpDomain {
    pub const ALL: &'static [Self] = &[
        Self::Workspace,
        Self::Tasks,
        Self::Notes,
        Self::Committees,
        Self::Kpis,
        Self::Objectives,
        Self::People,
        Self::Comments,
        Self::Notifications,
        Self::Account,
        Self::Admin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Tasks => "tasks",
            Self::Notes => "notes",
            Self::Committees => "committees",
            Self::Kpis => "kpis",
            Self::Objectives => "objectives",
            Self::People => "people",
            Self::Comments => "comments",
            Self::Notifications => "notifications",
            Self::Account => "account",
            Self::Admin => "admin",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "workspace" => Some(Self::Workspace),
            "tasks" => Some(Self::Tasks),
            "notes" => Some(Self::Notes),
            "committees" => Some(Self::Committees),
            "kpis" => Some(Self::Kpis),
            "objectives" => Some(Self::Objectives),
            "people" => Some(Self::People),
            "comments" => Some(Self::Comments),
            "notifications" => Some(Self::Notifications),
            "account" => Some(Self::Account),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Section)]
pub struct Mcp {
    /// Master switch for remote MCP and OAuth 2.1 issuance. Off by default.
    #[env("MCP_ENABLED", default = false)]
    pub enabled: bool,

    /// Emergency read-only fallback: blocks all write/mutation tools while keeping reads online.
    #[env("MCP_READ_ONLY", default = false)]
    pub read_only: bool,

    /// Canonical public HTTPS origin (e.g. `https://enan.example`, no trailing slash or path).
    #[env("MCP_PUBLIC_ORIGIN")]
    pub public_origin: Option<String>,

    /// Comma-separated list of enabled resource scopes (defaults to `enan.read`).
    #[env("MCP_ENABLED_SCOPES", separator = ",")]
    pub enabled_scopes: Vec<String>,

    /// Comma-separated scopes advertised in anonymous 401 challenges (defaults to enabled scopes).
    #[env("MCP_CHALLENGE_SCOPES", separator = ",")]
    pub challenge_scopes: Vec<String>,

    /// Whether `offline_access` (refresh token issuance) is permitted.
    #[env("MCP_ALLOW_OFFLINE_ACCESS", default = true)]
    pub allow_offline_access: bool,

    /// Comma-separated list of enabled domains (empty means all domains).
    #[env("MCP_ENABLED_DOMAINS", separator = ",")]
    pub enabled_domains: Vec<String>,

    /// Exact hosted OAuth callback URLs permitted during DCR and authorization.
    #[env("MCP_HOSTED_REDIRECT_URIS", separator = ",")]
    pub hosted_redirect_uris: Vec<String>,

    /// Whether native loopback callbacks (`http://127.0.0.1:<port>/callback`, `http://localhost:<port>/callback`)
    /// are permitted for Claude Code.
    #[env("MCP_ALLOW_LOOPBACK_REDIRECTS", default = true)]
    pub allow_loopback_redirects: bool,

    /// Explicit allowlist of browser `Origin` headers accepted on `/mcp`. Empty rejects all present Origins.
    #[env("MCP_ALLOWED_ORIGINS", separator = ",")]
    pub allowed_origins: Vec<String>,

    /// Extra `Host` header values permitted in addition to the canonical public origin's host.
    #[env("MCP_ALLOWED_HOSTS", separator = ",")]
    pub allowed_hosts: Vec<String>,

    /// Maximum decoded request body size in bytes (default 512 KiB).
    #[env("MCP_MAX_REQUEST_BYTES", default = 524288)]
    pub max_request_bytes: usize,

    /// Maximum serialized MCP response size in bytes (default 1 MiB).
    #[env("MCP_MAX_RESPONSE_BYTES", default = 1048576)]
    pub max_response_bytes: usize,

    /// Access token lifetime in seconds (default 900 = 15 minutes).
    #[env("MCP_ACCESS_TOKEN_TTL_SECONDS", default = 900)]
    pub access_token_ttl_seconds: u64,

    /// Refresh token and grant absolute lifetime in days (default 30 days).
    #[env("MCP_REFRESH_TOKEN_TTL_DAYS", default = 30)]
    pub refresh_token_ttl_days: u64,

    /// Single-use authorization code lifetime in seconds (default 60 seconds).
    #[env("MCP_AUTH_CODE_TTL_SECONDS", default = 60)]
    pub auth_code_ttl_seconds: u64,

    /// Browser approval request lifetime in seconds (default 600 = 10 minutes).
    #[env("MCP_APPROVAL_TTL_SECONDS", default = 600)]
    pub approval_ttl_seconds: u64,

    /// Write idempotency receipt retention in hours (default 24 hours).
    #[env("MCP_RECEIPT_TTL_HOURS", default = 24)]
    pub receipt_ttl_hours: u64,

    /// Maximum number of active dynamically registered clients.
    #[env("MCP_DCR_MAX_CLIENTS", default = 500)]
    pub dcr_max_clients: u64,

    /// Unused DCR registrations expire after this many days (default 7).
    #[env("MCP_DCR_UNUSED_TTL_DAYS", default = 7)]
    pub dcr_unused_ttl_days: u64,
}

/// Validated canonical origin and derived endpoints for an active MCP deployment.
#[derive(Clone, Debug)]
pub struct ValidatedMcpConfig {
    pub origin: String,
    pub host_header: String,
    pub resource: String,
    pub resource_metadata_url: String,
    pub authorization_server_metadata_url: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: String,
    pub revocation_endpoint: String,
    pub enabled_resource_scopes: Vec<String>,
    pub enabled_authz_scopes: Vec<String>,
    pub challenge_scopes: Vec<String>,
    pub enabled_domains: BTreeSet<McpDomain>,
    pub hosted_redirect_uris: BTreeSet<String>,
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub allow_loopback_redirects: bool,
    pub allow_offline_access: bool,
    pub read_only: bool,
}

impl Mcp {
    pub fn current() -> Self {
        laravel::config().section::<Self>().clone()
    }

    /// Validates configuration and returns canonical URLs and scopes. Fails closed if `enabled`
    /// is false or if `MCP_PUBLIC_ORIGIN` is missing or not a canonical HTTPS origin.
    pub fn validated(&self) -> Result<ValidatedMcpConfig, String> {
        if !self.enabled {
            return Err("MCP is disabled.".to_owned());
        }

        let raw_origin = self
            .public_origin
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "MCP_PUBLIC_ORIGIN is required when MCP_ENABLED=true.".to_owned())?;

        let parsed = parse_canonical_https_origin(raw_origin)?;
        let origin = canonical_origin_string(&parsed);
        let host = parsed
            .host_str()
            .ok_or_else(|| "MCP_PUBLIC_ORIGIN must include a host.".to_owned())?;
        let host_header = match parsed.port() {
            Some(port) if port != 443 => format!("{host}:{port}"),
            _ => host.to_owned(),
        };

        let raw_scopes: Vec<&str> = self
            .enabled_scopes
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let mut enabled_resource_scopes = Vec::new();
        if raw_scopes.is_empty() {
            enabled_resource_scopes.push(SCOPE_READ.to_owned());
        } else {
            for scope in ALL_RESOURCE_SCOPES {
                if raw_scopes.contains(scope) {
                    enabled_resource_scopes.push((*scope).to_owned());
                }
            }
        }
        if enabled_resource_scopes.is_empty() {
            return Err("MCP_ENABLED_SCOPES must enable at least one valid Enan scope.".to_owned());
        }

        let mut enabled_authz_scopes = enabled_resource_scopes.clone();
        if self.allow_offline_access {
            enabled_authz_scopes.push(SCOPE_OFFLINE_ACCESS.to_owned());
        }

        let challenge_scopes = if self.challenge_scopes.iter().any(|s| !s.trim().is_empty()) {
            let mut out = Vec::new();
            for scope in &enabled_resource_scopes {
                if self.challenge_scopes.iter().any(|s| s.trim() == scope) {
                    out.push(scope.clone());
                }
            }
            if out.is_empty() {
                vec![SCOPE_READ.to_owned()]
            } else {
                out
            }
        } else {
            enabled_resource_scopes.clone()
        };

        let enabled_domains = if self.enabled_domains.iter().any(|d| !d.trim().is_empty()) {
            let mut set = BTreeSet::new();
            for item in &self.enabled_domains {
                if item.trim().is_empty() {
                    continue;
                }
                let domain = McpDomain::parse(item)
                    .ok_or_else(|| format!("Unknown MCP domain in MCP_ENABLED_DOMAINS: {}", item.trim()))?;
                set.insert(domain);
            }
            set
        } else {
            McpDomain::ALL.iter().copied().collect()
        };

        let mut hosted_redirect_uris = BTreeSet::new();
        let raw_hosted: Vec<&str> = self
            .hosted_redirect_uris
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if raw_hosted.is_empty() {
            hosted_redirect_uris.insert(DEFAULT_HOSTED_CALLBACK.to_owned());
        } else {
            for trimmed in raw_hosted {
                validate_hosted_redirect_uri(trimmed)?;
                hosted_redirect_uris.insert(trimmed.to_owned());
            }
        }

        let mut allowed_hosts = vec![host.to_owned()];
        if let Some(port) = parsed.port() {
            allowed_hosts.push(format!("{host}:{port}"));
        } else {
            allowed_hosts.push(format!("{host}:443"));
        }
        for extra in &self.allowed_hosts {
            let trimmed = extra.trim();
            if !trimmed.is_empty() && !allowed_hosts.iter().any(|h| h.eq_ignore_ascii_case(trimmed)) {
                allowed_hosts.push(trimmed.to_owned());
            }
        }

        let mut allowed_origins = Vec::new();
        for raw in &self.allowed_origins {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let origin_url = parse_origin(trimmed)?;
            allowed_origins.push(canonical_origin_string(&origin_url));
        }

        Ok(ValidatedMcpConfig {
            resource: format!("{origin}/mcp"),
            resource_metadata_url: format!("{origin}/.well-known/oauth-protected-resource/mcp"),
            authorization_server_metadata_url: format!("{origin}/.well-known/oauth-authorization-server"),
            authorization_endpoint: format!("{origin}/oauth/authorize"),
            token_endpoint: format!("{origin}/oauth/token"),
            registration_endpoint: format!("{origin}/oauth/register"),
            revocation_endpoint: format!("{origin}/oauth/revoke"),
            origin,
            host_header,
            enabled_resource_scopes,
            enabled_authz_scopes,
            challenge_scopes,
            enabled_domains,
            hosted_redirect_uris,
            allowed_hosts,
            allowed_origins,
            allow_loopback_redirects: self.allow_loopback_redirects,
            allow_offline_access: self.allow_offline_access,
            read_only: self.read_only,
        })
    }
}

pub fn parse_canonical_https_origin(raw: &str) -> Result<Url, String> {
    if raw.ends_with('/') {
        return Err("MCP_PUBLIC_ORIGIN must not have a trailing slash.".to_owned());
    }
    let parsed = Url::parse(raw).map_err(|_| "MCP_PUBLIC_ORIGIN must be a valid HTTPS URL.".to_owned())?;
    if parsed.scheme() != "https" {
        return Err("MCP_PUBLIC_ORIGIN must use the https scheme.".to_owned());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("MCP_PUBLIC_ORIGIN must not contain userinfo.".to_owned());
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return Err("MCP_PUBLIC_ORIGIN must not contain a path.".to_owned());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("MCP_PUBLIC_ORIGIN must not contain a query or fragment.".to_owned());
    }
    if parsed.host_str().is_none() {
        return Err("MCP_PUBLIC_ORIGIN must include a host.".to_owned());
    }
    Ok(parsed)
}

fn parse_origin(raw: &str) -> Result<Url, String> {
    if raw.ends_with('/') {
        return Err(format!("Allowed origin must not end with '/': {raw}"));
    }
    let parsed = Url::parse(raw).map_err(|_| format!("Invalid origin URL: {raw}"))?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err(format!("Origin must use http or https: {raw}"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!("Origin must not include userinfo: {raw}"));
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return Err(format!("Origin must not include a path: {raw}"));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(format!("Origin must not include query or fragment: {raw}"));
    }
    Ok(parsed)
}

pub fn canonical_origin_string(url: &Url) -> String {
    let scheme = url.scheme();
    let host = url.host_str().unwrap_or_default();
    match (scheme, url.port()) {
        ("https", Some(443)) | ("http", Some(80)) | (_, None) => format!("{scheme}://{host}"),
        (_, Some(port)) => format!("{scheme}://{host}:{port}"),
    }
}

pub fn validate_hosted_redirect_uri(raw: &str) -> Result<(), String> {
    let parsed = Url::parse(raw).map_err(|_| format!("Invalid redirect URI: {raw}"))?;
    if parsed.scheme() != "https" {
        return Err(format!("Hosted redirect URI must use https: {raw}"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!("Redirect URI must not contain userinfo: {raw}"));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(format!("Redirect URI must not contain query or fragment: {raw}"));
    }
    let Some(host) = parsed.host_str() else {
        return Err(format!("Redirect URI must include a host: {raw}"));
    };
    if host.contains('*') {
        return Err(format!("Redirect URI must not use wildcards: {raw}"));
    }
    Ok(())
}

/// Validates a native loopback redirect URI (`http://127.0.0.1[:<port>]/callback` or `http://localhost[:<port>]/callback`).
/// Returns the canonical loopback host (`127.0.0.1` or `localhost`) when valid.
pub fn parse_loopback_redirect_uri(raw: &str, require_port: bool) -> Option<&'static str> {
    let parsed = Url::parse(raw).ok()?;
    if parsed.scheme() != "http" {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return None;
    }
    if parsed.path() != "/callback" {
        return None;
    }
    if require_port && parsed.port().is_none() {
        return None;
    }
    match parsed.host_str()? {
        "127.0.0.1" => Some("127.0.0.1"),
        "localhost" => Some("localhost"),
        _ => None,
    }
}

/// Returns true when a redirect URI sent to `/oauth/authorize` matches a registered redirect URI for
/// the client. For hosted clients, exact string equality is required. For native loopback clients,
/// only the port of a registered loopback host (`127.0.0.1` or `localhost`, path `/callback`) may vary.
pub fn redirect_uri_matches(registered: &[String], candidate: &str, is_native: bool) -> bool {
    if registered.iter().any(|uri| uri == candidate) {
        return true;
    }
    if !is_native {
        return false;
    }
    let Some(candidate_host) = parse_loopback_redirect_uri(candidate, true) else {
        return false;
    };
    registered
        .iter()
        .any(|uri| parse_loopback_redirect_uri(uri, false) == Some(candidate_host))
}
