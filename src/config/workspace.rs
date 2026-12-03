use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Workspace {
    /// The IANA timezone the office works in, which decides when "today" turns.
    #[env("WORKSPACE_TIMEZONE", default = "UTC")]
    pub timezone: String,
}
