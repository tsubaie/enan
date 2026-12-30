use std::sync::Arc;

use laravel::foundation::ApplicationBuilder;
use laravel::http::client::{self, Client};
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia, model};

use crate::ai::egress::EgressResolver;
use crate::config::ai::AiDeployment;
use crate::config::mail::WORKSPACE_MAILER;
use crate::http::middleware::{HandleInertiaRequests, apply_workspace_settings};
use crate::mail::SmtpTransport;
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, _| {
            // All AI API keys are stored encrypted in the application (`ai_providers`), never in `.env`.
            config.set(laravel::config::ai::Ai::default());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
            auth.tokens().prefix("enan_");
        })
        .with_routing(|routing, _| {
            routing
                .routes(routes::mcp::routes)
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .health("/up");
        })
        .with_services(|app| {
            app.mail().extend(WORKSPACE_MAILER, async |_, _| Ok(SmtpTransport));
            // AI-B02: refuse HTTP redirects and verify resolved IPs at socket connect time.
            let resolver = Arc::new(EgressResolver::from_deployment(app.config().section::<AiDeployment>()));
            app.instance(Client::new().configure_transport(move |transport| {
                transport
                    .redirect(client::reqwest::redirect::Policy::none())
                    .dns_resolver(Arc::clone(&resolver))
            }));
        })
        .with_middleware(|middleware, _| {
            // Production is reached through one reverse proxy on the same host, on a port bound to loopback...
            middleware.trust_proxies(["*"]);
            // NOTES-B23: a note's content is settled by its action, which keeps the gap after a list
            // marker that ends it; trimming here would take that gap.
            middleware.replace(TrimStrings::except(["content"]));
            // The Assistant and the voice uploads call `/api/v1` from the browser with its session...
            middleware.stateful_api();
            middleware.web(|web| {
                web.append(apply_workspace_settings);
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
