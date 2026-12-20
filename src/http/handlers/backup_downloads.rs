use laravel::http::Download;
use laravel::prelude::*;

use crate::actions::backups;
use crate::models::{BackupPolicy, User};

/// ADMIN-B44: a backup that no longer verifies is not offered.
pub async fn show(user: Authenticated<User>, Params(backup): Params<String>) -> laravel::Result<Download> {
    user.authorize(BackupPolicy::download, ()).await?;

    let Some(bytes) = backups::archive(&user, &backups::dir()?, &backup).await? else {
        laravel::abort!(404);
    };

    Ok(Download::new(format!("enan-backup-{backup}.zip"), bytes))
}
