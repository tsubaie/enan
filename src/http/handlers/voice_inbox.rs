use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use crate::actions;
use crate::actions::proposals::CommentTargetOption;
use crate::models::{Kpi, Person, Task, Unit, User};
use crate::support::locale::Locale;
use crate::support::tasks::today;

#[laravel::query]
pub struct VoiceInboxQuery {
    pub capture: Option<Uuid>,
}

#[derive(Serialize)]
struct KpiChoice {
    id: Uuid,
    name: String,
    unit: Unit,
}

/// VOICE-B09: personal voice inbox scoped strictly to the authenticated recorder.
pub async fn index(
    user: Authenticated<User>,
    Query(query): Query<VoiceInboxQuery>,
    request: Request,
) -> laravel::Result<Page> {
    let viewer = user.viewer_scope().await?;

    Ok(inertia::render(
        "voice/Index",
        props! {
            captures => inertia::lazy(async move || actions::voice_captures::inbox(&user).await),
            people => inertia::lazy(actions::people::assignable),
            committees => inertia::lazy(async move || actions::committees::choices(None, viewer).await),
            kpis => inertia::lazy(async move || {
                let rows = Kpi::query()
                    .filter(Kpi::live())
                    .filter(Kpi::visible_to(viewer))
                    .order_by(Kpi::sort_order)
                    .order_by(Kpi::id)
                    .get()
                    .await?;
                Ok::<Vec<KpiChoice>, laravel::Error>(
                    rows.into_iter()
                        .map(|kpi| KpiChoice { id: kpi.id, name: kpi.name, unit: kpi.unit })
                        .collect(),
                )
            }),
            comment_targets => inertia::lazy(async move || {
                let tasks = Task::query()
                    .filter(Task::live() & Task::open())
                    .filter(Task::directly_visible_to(viewer))
                    .order_by(Task::updated_at.desc())
                    .order_by(Task::id.desc())
                    .limit(40)
                    .get()
                    .await?;
                let people = Person::query()
                    .filter(Person::live())
                    .order_by(Person::full_name)
                    .order_by(Person::id)
                    .limit(60)
                    .get()
                    .await?;

                let mut targets = Vec::with_capacity(tasks.len() + people.len());
                for task in tasks {
                    targets.push(CommentTargetOption {
                        entity_type: "task".to_owned(),
                        id: task.id,
                        label: task.title,
                    });
                }
                for person in people {
                    targets.push(CommentTargetOption {
                        entity_type: "person".to_owned(),
                        id: person.id,
                        label: person.full_name,
                    });
                }
                Ok::<Vec<CommentTargetOption>, laravel::Error>(targets)
            }),
            tags => inertia::lazy(async move || {
                Ok::<Vec<String>, laravel::Error>(
                    actions::notes::tags(viewer).await?.into_iter().map(|entry| entry.tag).collect(),
                )
            }),
            today => today()?,
            selected => query.capture,
            messages => Locale::of(&request).messages(&["common", "voice", "notes", "tasks", "committees", "kpis", "errors"]),
        },
    ))
}
