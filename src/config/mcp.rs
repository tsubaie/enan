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
