use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Workspace {
    #[env("WORKSPACE_TIMEZONE", default = "UTC")]
    pub timezone: String,
    #[env("COMMENTS_MAX_PINNED", default = 1)]
    pub max_pinned_comments: usize,
    #[env("ADMIN_EMAIL")]
    pub admin_email: Option<String>,
    #[env("ADMIN_PASSWORD")]
    pub admin_password: Option<String>,
}
