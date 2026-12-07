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
    /// Allow connecting to loopback, private, or internal network SMTP relays.
    #[env("SMTP_ALLOW_PRIVATE", default = false)]
    pub allow_private: bool,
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
    /// ADMIN-B51: the install's own Arabic faces. Empty or missing means Noto Sans Arabic.
    #[env("FONTS_DIR", default = "storage/app/fonts")]
    pub fonts_dir: String,
    /// ADMIN-B54: the release and the commit the image was built from; the image's build sets both.
    #[env("ENAN_VERSION")]
    pub version: Option<String>,
    #[env("ENAN_REVISION")]
    pub revision: Option<String>,
    /// ADMIN-B56: where the updater leaves its status and reads Administration's requests.
    #[env("ENAN_UPDATER_DIR", default = "storage/app/updater")]
    pub updater_dir: String,
    /// Where the updater keeps its own recovery state (`state.json`), isolated from the app container.
    #[env("ENAN_UPDATER_STATE_DIR")]
    pub updater_state_dir: Option<String>,
    #[env("ENAN_DOCKER_SOCKET", default = "/var/run/docker.sock")]
    pub docker_socket: String,
    #[env("ENAN_APP_SERVICE", default = "app")]
    pub app_service: String,
    #[env("ENAN_UPDATE_INTERVAL_SECONDS", default = 86400)]
    pub update_interval_seconds: u64,
    #[env("ENAN_HEALTH_TIMEOUT_SECONDS", default = 180)]
    pub health_timeout_seconds: u64,
    #[env("ENAN_STOP_TIMEOUT_SECONDS", default = 35)]
    pub stop_timeout_seconds: u64,
    /// Docker names a container's host after its id.
    #[env("HOSTNAME")]
    pub hostname: Option<String>,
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

redacted_debug!(MailServer, Operations);
