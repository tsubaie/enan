use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia, model};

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
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .routes(routes::mcp::routes)
                .web(routes::web::routes)
                .health("/up");
        })
        .with_services(|app| {
            app.mail().extend(WORKSPACE_MAILER, async |_, _| Ok(SmtpTransport));
        })
        .with_middleware(|middleware, _| {
            // Production is reached through one reverse proxy on the same host, on a port bound to loopback...
            middleware.trust_proxies(["*"]);
            // NOTES-B23: a note's content is settled by its action, which keeps the gap after a list
            // marker that ends it; trimming here would take that gap.
            middleware.replace(TrimStrings::except(["content"]));
            middleware.web(|web| {
                web.append(apply_workspace_settings);
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
