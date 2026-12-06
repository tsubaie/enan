use laravel::config::Section;

/// ADMIN-B60: the outgoing mail server from the server's environment. One saved in Administration takes its place.
#[derive(Clone, Section)]
pub struct MailServer {
    #[env("SMTP_HOST")]
    pub host: Option<String>,
    #[env("SMTP_PORT", default = 587)]
    pub port: i64,
    #[env("SMTP_USER")]
    pub user: Option<String>,
    #[env("SMTP_PASSWORD")]
    pub password: Option<String>,
    #[env("MAIL_FROM")]
    pub from: Option<String>,
}

/// ADMIN-B23: the AI provider's key from the server's environment. One saved in Administration takes its place.
#[derive(Clone, Section)]
pub struct OpenRouter {
    #[env("OPENROUTER_API_KEY")]
    pub api_key: Option<String>,
    #[env("OPENROUTER_URL", default = "https://openrouter.ai/api/v1")]
    pub url: String,
}

/// ADMIN-B02 and ADMIN-B12: what only the operator of the server sets.
#[derive(Clone, Section)]
pub struct Operations {
    /// `/recovery` exists only while this is set.
    #[env("RECOVERY_TOKEN")]
    pub recovery_token: Option<String>,
    /// Where backups are written, beside the database by default.
    #[env("BACKUP_DIR", default = "storage/app/backups")]
    pub backup_dir: String,
}

// The sections hold secrets, so their debug output names them without their values...
macro_rules! redacted_debug {
    ($($section:ident),*) => {$(
        impl std::fmt::Debug for $section {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($section), "([redacted])"))
            }
        }
    )*};
}

redacted_debug!(MailServer, OpenRouter, Operations);
