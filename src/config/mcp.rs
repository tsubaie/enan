use laravel::config::Section;

/// MCP-B01: the Claude connector. Everything about its address follows from `APP_URL`.
#[derive(Clone, Section)]
pub struct Mcp {
    #[env("MCP_ENABLED", default = false)]
    pub enabled: bool,
    /// MCP-B20: with it on, every connection can only read, whatever its member allowed.
    #[env("MCP_READ_ONLY", default = false)]
    pub read_only: bool,
}

pub fn enabled() -> bool {
    laravel::config().section::<Mcp>().enabled
}

pub fn writable() -> bool {
    !laravel::config().section::<Mcp>().read_only
}

/// The address a path has for an app outside the browser, such as `https://enan.example/mcp`.
pub fn address(path: &str) -> String {
    format!("{}{path}", laravel::config().app.url.trim_end_matches('/'))
}

/// MCP-B03: the one resource a connection is for, which is also what a member pastes into Claude.
pub fn resource() -> String {
    address("/mcp")
}

/// The browser origin of `APP_URL` with an explicit port so `rmcp` matches only that exact port
/// without logging its portless-origin warning on startup.
pub fn origin() -> String {
    origin_with_port(&address(""))
}

fn origin_with_port(base: &str) -> String {
    let Some((scheme, rest)) = base.split_once("://") else {
        return base.to_owned();
    };
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next().unwrap_or_default();
    let has_port = if let Some(after_bracket) = authority.strip_prefix('[') {
        after_bracket.contains("]:")
    } else {
        authority.contains(':')
    };
    if has_port {
        return format!("{scheme}://{authority}");
    }

    match scheme.as_str() {
        "https" => format!("{scheme}://{authority}:443"),
        "http" => format!("{scheme}://{authority}:80"),
        _ => format!("{scheme}://{authority}"),
    }
}

#[cfg(test)]
mod tests {
    use super::origin_with_port;

    #[test]
    fn adds_default_port_to_portless_origins() {
        assert_eq!(origin_with_port("https://enan.example"), "https://enan.example:443");
        assert_eq!(origin_with_port("HTTPS://enan.example"), "https://enan.example:443");
        assert_eq!(origin_with_port("http://localhost"), "http://localhost:80");
        assert_eq!(origin_with_port("http://localhost:8000"), "http://localhost:8000");
        assert_eq!(
            origin_with_port("https://enan.example:8443/sub"),
            "https://enan.example:8443"
        );
        assert_eq!(origin_with_port("http://[::1]"), "http://[::1]:80");
        assert_eq!(origin_with_port("http://[::1]:8080"), "http://[::1]:8080");
    }
}
