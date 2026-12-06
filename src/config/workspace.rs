use laravel::config::Section;

#[derive(Clone, Section)]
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

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("timezone", &self.timezone)
            .field("max_pinned_comments", &self.max_pinned_comments)
            .field("admin_email", &self.admin_email)
            .field("admin_password", &self.admin_password.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}
