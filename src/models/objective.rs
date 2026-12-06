use laravel::auth::policy;
use laravel::db::Condition;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};

use crate::config::workspace::Workspace;
use crate::models::{Kpi, User};

/// KPIS-B06: what the scorecard is organised by, in an order set by hand.
#[model]
pub struct Objective {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub sort_order: i64,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[has_many(filter = Kpi::deleted_at.is_null())]
    pub kpis: HasMany<Kpi>,
}

impl Objective {
    pub fn live() -> Condition {
        Objective::deleted_at.is_null()
    }
}

pub struct ObjectivePolicy;

#[policy]
impl ObjectivePolicy {
    /// Objectives are read by every member: the KPI picker and the objective facet need them.
    pub fn view_any(_user: &User) -> bool {
        true
    }

    /// Objectives are written by an administrator.
    pub fn manage(user: &User) -> bool {
        Self::is_administrator(user)
    }
}

impl ObjectivePolicy {
    // shortcut: users carry no role yet, so the administrator is the seeded member (ADMIN_EMAIL, or the local default); read the role here once users have one.
    fn is_administrator(user: &User) -> bool {
        let config = laravel::config();
        let workspace = config.section::<Workspace>();

        match workspace.admin_email.as_deref().filter(|email| !email.is_empty()) {
            Some(email) => user.email.eq_ignore_ascii_case(email),
            None => config.app.env.is_local() && user.email == "admin@example.local",
        }
    }
}

#[factory(Objective)]
pub struct ObjectiveFactory;

impl ObjectiveFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Objective> {
        create!(Objective { name: fake.sentence() })
    }

    pub fn named(self, name: &'static str) -> Self {
        self.state(move |objective, _| objective.name(name))
    }

    pub fn placed(self, order: i64) -> Self {
        self.state(move |objective, _| objective.sort_order(order))
    }

    pub fn trashed(self) -> Self {
        self.state(|objective, _| {
            objective
                .deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
