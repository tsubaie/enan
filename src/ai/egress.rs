use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};

use laravel::http::client::reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::Url;

use crate::config::ai::AiDeployment;
use crate::models::AiProviderKind;
use crate::support::net::{is_non_public_ip, is_private_or_local_host, strip_ipv6_brackets};

/// Why an AI endpoint destination was rejected (AI-B02, AI-B03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EgressError {
    /// Missing custom URL for a provider that requires one (Ollama / OpenAI-compatible).
    BaseUrlRequired,
    /// Malformed URL, unsupported scheme, credentials in URL, or query/fragment present.
    InvalidUrl,
    /// Cloud metadata host or IP — unconditionally blocked even when private endpoints are enabled.
    MetadataBlocked,
    /// Non-public IP or internal host when deployment has not approved private/local endpoints.
    PrivateEndpointBlocked,
    /// External endpoint attempted while workspace `ai.local_only` mode is enabled.
    ExternalBlockedByLocalOnly,
    /// DNS lookup failed or returned a blocked address.
    ResolutionBlocked,
}

impl EgressError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::BaseUrlRequired => "base_url_required",
            Self::InvalidUrl => "invalid_url",
            Self::MetadataBlocked => "metadata_blocked",
            Self::PrivateEndpointBlocked => "private_endpoint_blocked",
            Self::ExternalBlockedByLocalOnly => "local_only_blocked",
            Self::ResolutionBlocked => "network",
        }
    }
}

/// Typed connect-time DNS refusal surfaced through `reqwest` error chains so callers get exact error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EgressBlockedError(pub EgressError);

impl fmt::Display for EgressBlockedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "blocked destination ({})", self.0.code())
    }
}

impl std::error::Error for EgressBlockedError {}

/// A validated, canonical AI destination ready for persistence or execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEndpoint {
    /// Canonical base URL without trailing slash (used for same-endpoint credential preservation).
    pub canonical_url: String,
    /// Host name without credentials or path (safe for UI display and audit metadata).
    pub host: String,
    /// Port (explicit or scheme default).
    pub port: u16,
    /// True when the destination is a deployment-approved local/private endpoint.
    pub is_local: bool,
    /// Safe display label (e.g., `openrouter.ai` or `127.0.0.1:11434`).
    pub destination_label: String,
}

impl ValidatedEndpoint {
    pub const fn destination_kind(&self) -> &'static str {
        if self.is_local { "local" } else { "external" }
    }
}

/// Parse, canonicalize, and validate an AI endpoint against deployment trust and `local_only` policy.
/// Connect-time DNS resolution is enforced on the HTTP client by [`EgressResolver`].
pub fn validate_endpoint(
    provider: AiProviderKind,
    custom_base_url: Option<&str>,
    local_only: bool,
) -> Result<ValidatedEndpoint, EgressError> {
    let raw = match custom_base_url.map(str::trim).filter(|value| !value.is_empty()) {
        Some(url) => url,
        None => provider.default_base_url().ok_or(EgressError::BaseUrlRequired)?,
    };

    let mut parsed = Url::parse(raw).map_err(|_| EgressError::InvalidUrl)?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(EgressError::InvalidUrl);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(EgressError::InvalidUrl);
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(EgressError::InvalidUrl);
    }

    let host = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .filter(|host| !host.is_empty())
        .ok_or(EgressError::InvalidUrl)?;
    let port = parsed.port_or_known_default().ok_or(EgressError::InvalidUrl)?;

    if is_metadata_host(&host) {
        return Err(EgressError::MetadataBlocked);
    }

    // Normalize trailing slash so `https://openrouter.ai/api/v1/` and `https://openrouter.ai/api/v1` match.
    let trimmed_path = parsed.path().trim_end_matches('/').to_owned();
    parsed.set_path(&trimmed_path);
    let canonical_url = parsed.as_str().trim_end_matches('/').to_owned();

    let config = laravel::config();
    let deployment = config.section::<AiDeployment>();
    let explicitly_listed = matches_approved_local_endpoint(&canonical_url, &deployment.approved_local_endpoints());
    let host_is_private = is_private_or_local_host(&host);

    if host_is_private {
        if !deployment.allow_private && !explicitly_listed {
            return Err(EgressError::PrivateEndpointBlocked);
        }
    } else if parsed.scheme() != "https" && !explicitly_listed {
        // Plain HTTP is only ever permitted for deployment-approved local/private endpoints.
        return Err(EgressError::InvalidUrl);
    }

    let is_local = host_is_private || explicitly_listed;

    if local_only && !is_local {
        return Err(EgressError::ExternalBlockedByLocalOnly);
    }

    let destination_label = match parsed.port() {
        Some(explicit_port) => format!("{host}:{explicit_port}"),
        None => host.clone(),
    };

    Ok(ValidatedEndpoint {
        canonical_url,
        host,
        port,
        is_local,
        destination_label,
    })
}

/// Connect-time `reqwest` DNS resolver that rejects cloud metadata IPs unconditionally and rejects
/// non-public IPs unless approved by deployment config, closing DNS rebinding windows (AI-B02).
///
/// Captures deployment trust settings at startup so `resolve` never reads task-local application
/// context (which `hyper`'s background connection tasks do not inherit).
#[derive(Debug, Clone)]
pub struct EgressResolver {
    allow_private: bool,
    approved_hosts: Vec<String>,
}

impl EgressResolver {
    pub fn from_deployment(deployment: &AiDeployment) -> Self {
        Self {
            allow_private: deployment.allow_private,
            approved_hosts: deployment.approved_local_hosts(),
        }
    }
}

impl Resolve for EgressResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_ascii_lowercase();
        let allow_local = self.allow_private || self.approved_hosts.iter().any(|allowed| allowed == &host);

        Box::pin(async move {
            type DnsError = Box<dyn std::error::Error + Send + Sync>;

            if is_metadata_host(&host) {
                return Err(Box::new(EgressBlockedError(EgressError::MetadataBlocked)) as DnsError);
            }

            let host_for_lookup = host.clone();
            let lookup = tokio::task::spawn_blocking(move || {
                (host_for_lookup.as_str(), 0_u16)
                    .to_socket_addrs()
                    .map(|iter| iter.collect::<Vec<_>>())
            });
            let addresses = tokio::time::timeout(std::time::Duration::from_secs(5), lookup)
                .await
                .map_err(|_| Box::new(io::Error::new(io::ErrorKind::TimedOut, "DNS lookup timed out")) as DnsError)?
                .map_err(|error| Box::new(io::Error::other(error.to_string())) as DnsError)?
                .map_err(|error| Box::new(error) as DnsError)?;

            let allowed = filter_resolved_addrs(&addresses, allow_local)
                .map_err(|error| Box::new(EgressBlockedError(error)) as DnsError)?;

            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

fn filter_resolved_addrs(addresses: &[SocketAddr], allow_local: bool) -> Result<Vec<SocketAddr>, EgressError> {
    if addresses.is_empty() {
        return Err(EgressError::ResolutionBlocked);
    }

    for addr in addresses {
        let ip = addr.ip();
        if is_metadata_ip(ip) {
            return Err(EgressError::MetadataBlocked);
        }
        if !allow_local && is_non_public_ip(ip) {
            return Err(EgressError::PrivateEndpointBlocked);
        }
    }

    Ok(addresses.to_vec())
}

fn matches_approved_local_endpoint(canonical_url: &str, approved: &[String]) -> bool {
    let lower = canonical_url.to_ascii_lowercase();
    approved.iter().any(|prefix| {
        lower == *prefix
            || lower
                .strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

pub fn is_metadata_host(host: &str) -> bool {
    let clean = strip_ipv6_brackets(host).trim_end_matches('.');

    if matches!(
        clean,
        "metadata" | "metadata.google.internal" | "metadata.goog" | "instance-data" | "instance-data.ec2.internal"
    ) {
        return true;
    }

    clean.parse::<IpAddr>().is_ok_and(is_metadata_ip)
}

pub fn is_metadata_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4 == Ipv4Addr::new(169, 254, 169, 254)
                || v4 == Ipv4Addr::new(169, 254, 170, 2)
                || v4 == Ipv4Addr::new(100, 100, 100, 200)
                || v4.is_link_local()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_metadata_ip(IpAddr::V4(mapped));
            }
            v6 == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254) || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_hosts_and_ips_are_always_blocked() {
        for host in [
            "169.254.169.254",
            "169.254.170.2",
            "100.100.100.200",
            "metadata.google.internal",
            "metadata.goog",
            "[fd00:ec2::254]",
            "[::ffff:169.254.169.254]",
            "[fe80::1]",
        ] {
            assert!(is_metadata_host(host), "{host} must be blocked as metadata");
        }
    }

    #[test]
    fn private_and_public_hosts_are_classified_accurately() {
        for local in [
            "localhost",
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.20",
            "ollama",
            "gpu.local",
            "[::1]",
        ] {
            assert!(is_private_or_local_host(local), "{local} should be local/private");
        }
        for public in [
            "openrouter.ai",
            "api.openai.com",
            "api.anthropic.com",
            "generativelanguage.googleapis.com",
            "1.1.1.1",
        ] {
            assert!(!is_private_or_local_host(public), "{public} should be public");
        }
    }

    #[test]
    fn filter_resolved_addrs_blocks_metadata_even_when_local_allowed_and_blocks_private_when_disallowed() {
        let meta: SocketAddr = "169.254.169.254:80".parse().unwrap();
        let loopback: SocketAddr = "127.0.0.1:11434".parse().unwrap();
        let public: SocketAddr = "1.1.1.1:443".parse().unwrap();

        assert_eq!(filter_resolved_addrs(&[meta], true), Err(EgressError::MetadataBlocked));
        assert_eq!(
            filter_resolved_addrs(&[loopback], false),
            Err(EgressError::PrivateEndpointBlocked)
        );
        assert_eq!(filter_resolved_addrs(&[loopback], true), Ok(vec![loopback]));
        assert_eq!(filter_resolved_addrs(&[public], false), Ok(vec![public]));
        assert_eq!(filter_resolved_addrs(&[], false), Err(EgressError::ResolutionBlocked));
    }

    #[tokio::test]
    async fn egress_resolver_runs_outside_application_context_and_blocks_metadata_and_localhost() {
        // Runs on a bare tokio runtime with NO Laravel Application context (mirroring hyper's background tasks).
        let strict = EgressResolver::from_deployment(&AiDeployment {
            allow_private: false,
            local_endpoints: None,
        });

        let meta_err = strict
            .resolve("metadata.google.internal".parse().unwrap())
            .await
            .err()
            .expect("metadata must fail");
        assert_eq!(
            meta_err.downcast_ref::<EgressBlockedError>(),
            Some(&EgressBlockedError(EgressError::MetadataBlocked))
        );

        let local_err = strict
            .resolve("localhost".parse().unwrap())
            .await
            .err()
            .expect("localhost must fail when private disallowed");
        assert_eq!(
            local_err.downcast_ref::<EgressBlockedError>(),
            Some(&EgressBlockedError(EgressError::PrivateEndpointBlocked))
        );

        let permissive = EgressResolver::from_deployment(&AiDeployment {
            allow_private: true,
            local_endpoints: None,
        });
        assert!(permissive.resolve("localhost".parse().unwrap()).await.is_ok());
    }
}
