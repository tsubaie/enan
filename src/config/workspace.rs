use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Workspace {
    #[env("WORKSPACE_TIMEZONE", default = "UTC")]
    pub timezone: String,
}
