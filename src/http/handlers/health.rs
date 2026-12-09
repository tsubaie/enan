use std::time::Duration;

use laravel::config::queue::ConnectionConfig;
use laravel::prelude::*;
use laravel::{db, redis};
use serde_json::json;

use crate::config::services::Operations;

/// ADMIN-B54: what an image says about itself, for the image's smoke test and the updater: whether
/// it reaches its database, and the version and commit it was built from. Public and signed-out.
/// When the queue runs on Redis it also says whether Redis answers, without changing the status:
/// the database alone decides whether the app is up.
pub async fn show() -> Response {
    let config = laravel::config();
    let operations = config.section::<Operations>();
    let reachable = db::query!("SELECT 1").scalar::<i32>().await.is_ok();
    let mut body = json!({
        "db": reachable,
        "version": operations.version,
        "revision": operations.revision,
    });

    if let Some(ConnectionConfig::Redis(queue)) = config.queue.connections.get(&config.queue.default) {
        body["redis"] = json!(answers(&queue.connection).await);
    }

    if reachable {
        Json(body).into_response()
    } else {
        Json(body).with_status(StatusCode::SERVICE_UNAVAILABLE)
    }
}

// The updater gives /health five seconds, so a stalled Redis must not hold the answer that long.
async fn answers(connection: &str) -> bool {
    let Ok(redis) = redis::connection(connection) else {
        return false;
    };
    let pong = tokio::time::timeout(Duration::from_secs(1), redis.command::<String>("PING")).await;

    matches!(pong, Ok(Ok(_)))
}
