use laravel::db;
use laravel::prelude::*;
use serde_json::json;

use crate::config::services::Operations;

/// ADMIN-B54: what an image says about itself, for the image's smoke test and the updater: whether
/// it reaches its database, and the version and commit it was built from. Public and signed-out.
pub async fn show() -> Response {
    let config = laravel::config();
    let operations = config.section::<Operations>();
    let reachable = db::query!("SELECT 1").scalar::<i32>().await.is_ok();
    let body = Json(json!({
        "db": reachable,
        "version": operations.version,
        "revision": operations.revision,
    }));

    if reachable {
        body.into_response()
    } else {
        body.with_status(StatusCode::SERVICE_UNAVAILABLE)
    }
}
