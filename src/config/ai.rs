use laravel::config::Section;
use url::Url;

/// Deployment-level network trust for AI provider endpoints.
///
/// All AI provider API keys are stored encrypted in the application database (`ai_providers`),
/// never in `.env`. Environment variables here only define which private or local network
/// endpoints the server operator trusts this deployment to reach (AI-B02, AI-B03).
#[derive(Clone, Debug, Section)]
pub struct AiDeployment {
    /// Allow connecting to explicitly configured local or private-network AI endpoints (e.g., Ollama).
    /// Cloud metadata addresses remain unconditionally blocked.
    #[env("AI_ALLOW_PRIVATE", default = false)]
    pub allow_private: bool,
    /// Comma-separated list of deployment-approved local/private base URL origins
    /// (e.g., `http://127.0.0.1:11434,http://ollama:11434`).
    #[env("AI_LOCAL_ENDPOINTS")]
    pub local_endpoints: Option<String>,
}

impl AiDeployment {
    /// Parsed list of canonical deployment-approved local endpoint prefixes (default ports and trailing slashes stripped).
    pub fn approved_local_endpoints(&self) -> Vec<String> {
        self.local_endpoints
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .filter_map(canonicalize_prefix)
            .collect()
    }

    /// Lowercased hostnames extracted from `approved_local_endpoints`, used by the connect-time DNS guard.
    pub fn approved_local_hosts(&self) -> Vec<String> {
        self.approved_local_endpoints()
            .into_iter()
            .filter_map(|prefix| Url::parse(&prefix).ok())
            .filter_map(|url| url.host_str().map(str::to_ascii_lowercase))
            .collect()
    }
}

fn canonicalize_prefix(raw: &str) -> Option<String> {
    let mut parsed = Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let trimmed_path = parsed.path().trim_end_matches('/').to_owned();
    parsed.set_path(&trimmed_path);

    Some(parsed.as_str().trim_end_matches('/').to_ascii_lowercase())
}
