use laravel::config::filesystems::{Filesystems, LocalDisk};
use laravel::config::{self, Env};

/// Local disk holding optional custom Arabic font files (`FONTS_DIR`).
pub const FONTS_DISK: &str = "fonts";
/// Local disk holding workspace database backups (`BACKUP_DIR`).
pub const BACKUPS_DISK: &str = "backups";

#[config::section]
fn filesystems(env: &Env) -> Filesystems {
    let mut filesystems = Filesystems::from_env(env);
    let fonts_dir = env
        .get::<String>("FONTS_DIR")
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| "storage/app/fonts".to_owned());
    let backup_dir = env
        .get::<String>("BACKUP_DIR")
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| "storage/app/backups".to_owned());

    filesystems.add_disk(FONTS_DISK, LocalDisk::new(fonts_dir));
    filesystems.add_disk(BACKUPS_DISK, LocalDisk::new(backup_dir));

    filesystems
}
