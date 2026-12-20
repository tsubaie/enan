use laravel::prelude::*;
use laravel::storage;
use laravel::stream::TryStreamExt;

use crate::config::filesystems::FONTS_DISK;
use crate::support::fonts::{css, face};

/// ADMIN-B51: the stylesheet (`faces.css`) or one face. Public, because the sign-in page is set in the same type.
pub async fn show(Params(file): Params<String>) -> laravel::Result<Response> {
    let disk = storage::disk(FONTS_DISK)?;

    if file == "faces.css" {
        let entries: Vec<String> = disk.files("").try_collect().await?;
        let mut faces: Vec<_> = entries.iter().filter_map(|name| face(name)).collect();
        faces.sort_by(|a, b| a.file.cmp(&b.file));

        return Ok(css(&faces).with_headers([
            ("content-type", "text/css; charset=utf-8"),
            ("cache-control", "public, max-age=300"),
        ]));
    }
    if face(&file).is_none() {
        laravel::abort!(404);
    }

    Ok(disk
        .response(&file)?
        .content_type("font/woff2")
        .with_header("cache-control", "public, max-age=86400")
        .into_response())
}
