use laravel::http::Download;
use laravel::prelude::*;

use crate::actions;
use crate::models::{BackupPolicy, User};

/// ADMIN-B14: the workspace's data as one zip.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Download> {
    user.authorize(BackupPolicy::export, ()).await?;

    let bytes = actions::exports::build(&user).await?;
    let day = laravel::now().format("%Y-%m-%d");

    Ok(Download::new(format!("enan-export-{day}.zip"), bytes))
}
