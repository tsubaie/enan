use laravel::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::{settings, setup};
use crate::config::services::Operations;
use crate::support::settings::NAME;

/// MOBILE-B02: raised by one with each addition to the API that the app has to ask for.
pub const API_VERSION: u32 = 4;

#[derive(Serialize, JsonSchema)]
pub struct Workspace {
    /// Tells the app that the address it was given is an Enan.
    app: &'static str,
    name: String,
    /// The release, or nothing in a build that is not one.
    version: Option<String>,
    api_version: u32,
    setup_complete: bool,
}

/// MOBILE-B01: public and signed-out, so it says nothing about the members.
pub async fn show() -> laravel::Result<Json<Workspace>> {
    Ok(Json(Workspace {
        app: "enan",
        name: settings::text(NAME).await?,
        version: laravel::config().section::<Operations>().version.clone(),
        api_version: API_VERSION,
        setup_complete: setup::is_complete().await?,
    }))
}
