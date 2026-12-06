use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::actions;
use crate::actions::audit::{CHANGES, EntryFilter, KINDS};
use crate::models::{AuditEntryPolicy, User};
use crate::support::locale::Locale;

#[laravel::query]
pub struct AuditFilters {
    kind: Option<String>,
    change: Option<String>,
    from: Option<Date>,
    to: Option<Date>,
    limit: Option<u64>,
}

/// ADMIN-B16: the audit log, narrowed by kind, by what was done and by a span of days.
pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<AuditFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(AuditEntryPolicy::view_any, ()).await?;

    let filter = EntryFilter {
        kind: filters.kind,
        change: filters.change,
        from: filters.from,
        to: filters.to,
        limit: filters.limit,
    };
    let zone = actions::settings::text("workspace.timezone").await?;
    let (entries, more) = actions::audit::entries(&filter, &zone).await?;

    Ok(inertia::render(
        "admin/Audit",
        props! {
            entries => entries,
            more => more,
            kinds => KINDS.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
            changes => CHANGES.iter().map(|(change, _)| *change).collect::<Vec<_>>(),
            filter => serde_json::json!({
                "kind": filter.kind, "change": filter.change, "from": filter.from, "to": filter.to,
            }),
            today => crate::support::tasks::today()?,
            timezone => zone,
            messages => Locale::of(&request).messages(&["common", "admin", "errors", "tasks", "committees", "notes", "kpis"]),
        },
    ))
}
