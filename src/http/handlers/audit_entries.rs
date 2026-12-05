use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::actions::audit::{CHANGES, EntryFilter, KINDS};
use crate::models::{AuditEntryPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B16: the audit log, narrowed by kind, by what was done and by a span of days.
pub async fn index(
    user: Authenticated<User>,
    Query(filter): Query<EntryFilter>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(AuditEntryPolicy::view_any, ()).await?;

    let zone = actions::settings::text("workspace.timezone").await?;

    Ok(inertia::render(
        "admin/Audit",
        props! {
            entries => actions::audit::entries(&filter, &zone).await?,
            kinds => KINDS.iter().map(|(kind, prefixes)| (*kind, *prefixes)).collect::<Vec<_>>(),
            changes => CHANGES.iter().map(|(change, words)| (*change, *words)).collect::<Vec<_>>(),
            filter => serde_json::json!({
                "kind": filter.kind, "change": filter.change, "from": filter.from, "to": filter.to,
            }),
            today => crate::support::tasks::today()?,
            timezone => zone,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}
