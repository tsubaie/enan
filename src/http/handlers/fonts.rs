use std::path::PathBuf;

use laravel::http::File;
use laravel::prelude::*;

use crate::config::services::Operations;
use crate::support::fonts::{css, face};

/// ADMIN-B51: the stylesheet (`faces.css`) or one face. Public, because the sign-in page is set in the same type.
pub async fn show(Params(file): Params<String>) -> laravel::Result<Response> {
    let dir = PathBuf::from(&laravel::config().section::<Operations>().fonts_dir);

    if file == "faces.css" {
        let mut faces: Vec<_> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| face(entry.ok()?.file_name().to_str()?))
            .collect();
        faces.sort_by(|a, b| a.file.cmp(&b.file));

        return Ok(css(&faces).with_headers([
            ("content-type", "text/css; charset=utf-8"),
            ("cache-control", "public, max-age=300"),
        ]));
    }
    if face(&file).is_none() {
        laravel::abort!(404);
    }

    Ok(File::new(dir.join(file))
        .content_type("font/woff2")
        .with_header("cache-control", "public, max-age=86400")
        .into_response())
}
