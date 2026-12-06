use laravel::http::Download;
use laravel::prelude::*;

use crate::actions;
use crate::models::{BackupPolicy, User};

/// ADMIN-B14: the workspace's data as one zip, built and sent at once.
pub async fn show(user: Authenticated<User>) -> laravel::Result<Download> {
    user.authorize(BackupPolicy::export, ()).await?;

    let bytes = actions::exports::build(&user).await?;
    let day = laravel::now().format("%Y-%m-%d");

    Ok(Download::new(format!("enan-export-{day}.zip"), bytes))
}
