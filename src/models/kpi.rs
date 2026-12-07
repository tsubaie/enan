use laravel::auth::{Access, policy};
use laravel::db::Condition;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Objective, Person, User, ViewerScope};
use crate::support::kpis::search_text;

/// Which way is better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Higher,
    Lower,
}

/// The cadence a KPI is reported on. It decides what a period is everywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Monthly,
    #[default]
    Quarterly,
    Annual,
}

impl Frequency {
    pub fn periods_per_year(self) -> i32 {
        match self {
            Self::Monthly => 12,
            Self::Quarterly => 4,
            Self::Annual => 1,
        }
    }
}

/// A closed list, so a value always carries a symbol a reader recognises.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Count,
    Percent,
    Sar,
    Usd,
    Points,
}

#[model(table = "kpis")]
pub struct Kpi {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub name: String,
    #[default]
    pub unit: Unit,
    #[default]
    pub direction: Direction,
    #[default]
    pub frequency: Frequency,
    pub category: Option<String>,
    pub objective_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub notes: Option<String>,
    #[default]
    pub sort_order: i64,
    /// KPIS-B30: whether the owner is reminded of a period that has no reading yet.
    #[default]
    pub reminders_enabled: bool,
    /// KPIS-B30: tracks the last period reminder independently of the 30-day notification purge.
    #[serde(skip)]
    pub last_reminded_at: Option<Date>,
    #[serde(skip)]
    pub last_reminded_owner_id: Option<Uuid>,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    // KPIS-B06: an objective in the trash is still the one the KPI names.
    #[belongs_to(foreign_key = "objective_id")]
    pub objective: BelongsTo<Option<Objective>>,
    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<Option<Person>>,
    #[has_many]
    pub readings: HasMany<KpiReading>,
    #[has_many]
    pub targets: HasMany<KpiTarget>,
}

impl Kpi {
    pub fn live() -> Condition {
        Kpi::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Kpi::deleted_at.is_not_null()
    }
}

/// KPIS-I01: a dated value; one live reading a KPI a date.
#[model(table = "kpi_readings")]
pub struct KpiReading {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub kpi_id: Uuid,
    pub reading_date: Date,
    pub value: Decimal,
    pub note: Option<String>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl KpiReading {
    pub fn live() -> Condition {
        KpiReading::deleted_at.is_null()
    }
}

/// KPIS-I02: the value a KPI is measured against in one period of one year.
#[model(table = "kpi_targets")]
pub struct KpiTarget {
    pub id: Uuid,
    pub kpi_id: Uuid,
    pub year: i32,
    pub period: i32,
    pub target_value: Decimal,
    pub created_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl KpiTarget {
    pub fn live() -> Condition {
        KpiTarget::deleted_at.is_null()
    }
}

impl Kpi {
    /// Filter for KPIs visible to `viewer`. `None` means the user sees all KPIs.
    pub fn visible_to(viewer: Option<ViewerScope>) -> Option<Condition> {
        let viewer = viewer?;
        let own = Kpi::created_by.eq(viewer.user_id);

        Some(match viewer.person_id {
            Some(person_id) => own | Kpi::owner_id.eq(person_id),
            None => own,
        })
    }
}

pub struct KpiPolicy;

#[policy]
impl KpiPolicy {
    fn before(user: &User, ability: &str) -> Option<bool> {
        if matches!(ability, "update" | "record_reading" | "set_targets" | "comment") {
            return None;
        }

        user.sees_all().then_some(true)
    }

    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub async fn view(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if Self::is_visible(user, kpi).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    /// Editing the KPI definition. A KPI in the trash is read, not written.
    pub async fn update(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if kpi.deleted_at.is_some() {
            return Ok(Access::deny("Trashed KPIs cannot be edited."));
        }
        if user.sees_all() || kpi.created_by == Some(user.id) {
            return Ok(Access::allow());
        }
        if Self::is_visible(user, kpi).await? {
            Ok(Access::deny("Only the creator can edit this KPI."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    /// Logging, editing, or deleting readings on a KPI the member created or owns.
    pub async fn record_reading(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if kpi.deleted_at.is_some() {
            return Ok(Access::deny("Trashed KPIs cannot be updated."));
        }
        if Self::is_visible(user, kpi).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    /// Only the KPI's assigned owner (or an administrator) may set targets.
    /// Unowned KPIs may be updated by their creator or full-workspace members.
    pub async fn set_targets(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if kpi.deleted_at.is_some() {
            return Ok(Access::deny("Trashed KPIs cannot be updated."));
        }
        if user.is_admin() {
            return Ok(Access::allow());
        }
        if let Some(owner_id) = kpi.owner_id {
            let person_id = user.linked_person_id().await?;
            if person_id == Some(owner_id) {
                return Ok(Access::allow());
            }
            if Self::is_visible(user, kpi).await? {
                return Ok(Access::deny("Only the KPI owner can set targets."));
            }
            return Ok(Access::deny_as_not_found());
        }
        if user.sees_all() || kpi.created_by == Some(user.id) {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn delete(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        Self::creator_only(user, kpi).await
    }

    pub async fn restore(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        Self::creator_only(user, kpi).await
    }

    pub fn reorder(user: &User) -> bool {
        user.sees_all()
    }

    pub async fn comment(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if kpi.deleted_at.is_some() {
            return Ok(Access::deny("Trashed KPIs cannot be commented on."));
        }
        if Self::is_visible(user, kpi).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

impl KpiPolicy {
    async fn is_visible(user: &User, kpi: &Kpi) -> laravel::Result<bool> {
        if user.sees_all() || kpi.created_by == Some(user.id) {
            return Ok(true);
        }

        let person_id = user.linked_person_id().await?;
        Ok(person_id.is_some() && kpi.owner_id == person_id)
    }

    async fn creator_only(user: &User, kpi: &Kpi) -> laravel::Result<Access> {
        if kpi.created_by == Some(user.id) {
            return Ok(Access::allow());
        }
        if Self::is_visible(user, kpi).await? {
            Ok(Access::deny("Only the creator can modify this KPI."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[factory(Kpi)]
pub struct KpiFactory;

impl KpiFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Kpi> {
        let name = fake.sentence();

        create!(Kpi {
            search_text: search_text(&name, None, None),
            name: name,
        })
    }

    pub fn named(self, name: &'static str) -> Self {
        self.state(move |kpi, _| kpi.name(name).search_text(search_text(name, None, None)))
    }

    pub fn direction(self, direction: Direction) -> Self {
        self.state(move |kpi, _| kpi.direction(direction))
    }

    pub fn frequency(self, frequency: Frequency) -> Self {
        self.state(move |kpi, _| kpi.frequency(frequency))
    }

    pub fn serving(self, objective: &Objective) -> Self {
        let objective = objective.id;

        self.state(move |kpi, _| kpi.objective_id(objective))
    }

    pub fn owned_by(self, owner: &Person) -> Self {
        let owner = owner.id;

        self.state(move |kpi, _| kpi.owner_id(owner))
    }

    pub fn filed(self, category: &'static str) -> Self {
        self.state(move |kpi, _| kpi.category(category))
    }

    pub fn placed(self, order: i64) -> Self {
        self.state(move |kpi, _| kpi.sort_order(order))
    }

    pub fn trashed(self) -> Self {
        self.state(|kpi, _| {
            kpi.deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
