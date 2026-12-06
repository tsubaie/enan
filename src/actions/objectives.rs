use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::validation::Sometimes;
use serde::Serialize;

use crate::actions::audit;
use crate::models::{Objective, ObjectivePolicy, User};

#[laravel::input(fills = Objective)]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct NewObjective {
    #[validate(required, max_length(500))]
    pub name: String,
}

#[laravel::input(fills = Objective)]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct EditObjective {
    #[fill(skip)]
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub name: Sometimes<String>,
}

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct DeleteObjective {
    #[validate(required)]
    pub revision: i64,
}

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct OrderObjectives {
    #[validate(required, min_items(1), max_items(200), distinct)]
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct ObjectiveRow {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    /// How many KPIs not in the trash serve it.
    pub kpi_count: u64,
}

/// The objectives a KPI can be filed under, in the order set for them.
#[derive(Debug, Serialize)]
pub struct ObjectiveOption {
    pub id: Uuid,
    pub name: String,
}

pub async fn list() -> laravel::Result<Vec<ObjectiveRow>> {
    let objectives = ordered().with_count(Objective::kpis).get().await?;

    Ok(objectives
        .into_iter()
        .map(|objective| ObjectiveRow {
            kpi_count: objective.kpis.count(),
            id: objective.id,
            revision: objective.revision,
            name: objective.name,
        })
        .collect())
}

pub async fn options() -> laravel::Result<Vec<ObjectiveOption>> {
    let objectives = ordered().get().await?;

    Ok(objectives
        .into_iter()
        .map(|objective| ObjectiveOption {
            id: objective.id,
            name: objective.name,
        })
        .collect())
}

pub async fn create(user: &User, input: NewObjective) -> laravel::Result<Objective> {
    db::transaction(async |_| {
        let last: Option<i64> = Objective::query()
            .filter(Objective::live())
            .max(Objective::sort_order)
            .await?;

        let objective = create!(Objective {
            sort_order: last.map_or(0, |order| order + 1),
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await?;

        audit::record_diff(
            user,
            "objective.created",
            objective.id,
            audit::Changes::new()
                .named(&objective.name)
                .added("name", Some(objective.name.clone())),
        )
        .await?;

        Ok(objective)
    })
    .await
}

/// Whether the edit was saved: `false` means the objective has changed since the reader loaded it.
pub async fn update(user: &User, objective: &Objective, input: EditObjective) -> laravel::Result<bool> {
    let save = Objective::query()
        .filter(Objective::id.eq(objective.id) & Objective::revision.eq(input.revision) & Objective::live())
        .update()
        .fill(&input)
        .increment(Objective::revision, 1)
        .updated_by(user.id);

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(false);
        }

        let next = input.name.present().unwrap_or(&objective.name);
        audit::record_diff(
            user,
            "objective.updated",
            objective.id,
            audit::Changes::new()
                .named(next)
                .diff("name", Some(objective.name.clone()), Some(next.clone())),
        )
        .await?;

        Ok(true)
    })
    .await
}

/// KPIS-B06: its KPIs keep naming it, so the scorecard shows them under it as archived.
pub async fn delete(user: &User, objective: &Objective, input: DeleteObjective) -> laravel::Result<bool> {
    let delete = Objective::query()
        .filter(Objective::id.eq(objective.id) & Objective::revision.eq(input.revision) & Objective::live())
        .update()
        .increment(Objective::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(laravel::str::uuid7())
        .updated_by(user.id);

    db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        audit::record_diff(
            user,
            "objective.deleted",
            objective.id,
            audit::Changes::new()
                .named(&objective.name)
                .removed("name", Some(objective.name.clone())),
        )
        .await?;

        Ok(true)
    })
    .await
}

/// The objectives named take the places they held, in their new order. `false` when one is gone.
pub async fn reorder(user: &User, ids: &[Uuid]) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let held = Objective::query()
            .filter(Objective::id.is_in(ids) & Objective::live())
            .get()
            .await?;

        if held.len() != ids.len() {
            return Ok(false);
        }

        let mut places: Vec<i64> = held.iter().map(|objective| objective.sort_order).collect();
        places.sort_unstable();

        for (id, place) in ids.iter().zip(places) {
            Objective::query()
                .filter(Objective::id.eq(*id))
                .update()
                .sort_order(place)
                .await?;
        }

        audit::record(user, "objective.reordered", ids[0], None).await?;

        Ok(true)
    })
    .await
}

fn ordered() -> db::Builder<Objective> {
    Objective::query()
        .filter(Objective::live())
        .order_by(Objective::sort_order)
        .order_by(Objective::id)
}
