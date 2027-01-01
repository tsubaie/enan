use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use laravel::Enum;
use laravel::auth::Authorizable;
use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::pagination::{self, Paginator};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::tasks::{Owner, PastDay};
use crate::actions::{audit, comments, embeddings, settings};
use crate::events::{KpiLeftOffTarget, KpiReadingRecorded, KpiWentOffTarget};
use crate::models::{
    Direction, Frequency, Kpi, KpiPolicy, KpiReading, KpiTarget, Objective, Person, Unit, User, ViewerScope,
};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::json_schema::{Day, Moment};
use crate::support::kpis::{
    Compare, Facts, KpiSort, KpiView, MeasuredAt, Meta, Period, PeriodView, Point, Status, Target, Thresholds,
    needs_attention, search_text, severity,
};
use crate::support::search::normalize;
use crate::support::tasks::today;

const PAGE: u64 = 50;

/// The one place the scorecard reads its thresholds from.
pub async fn thresholds() -> laravel::Result<Thresholds> {
    // The setting is validated when saved (ADMIN-B09); anything unreadable falls back to the defaults.
    let saved = settings::get("kpis.status_thresholds").await?;

    Ok(serde_json::from_value(saved).unwrap_or_default())
}

/// KPIS-B26: a scorecard is a bounded instrument. This is how many live KPIs, and apart from them how
/// many deleted ones, one reading of it considers, so a full trash never crowds a live KPI out.
const CANDIDATES: u64 = 500;

// shortcut: the record shows and counts the newest 200 readings, 16 years of monthly ones; page when a KPI is read more often.
const READINGS_SHOWN: u64 = 200;
/// KPIS-B09: an earlier year is a slip of the keyboard; targets start here too.
const FIRST_YEAR: i16 = 1900;

/// A facet that names one record, or the records that name none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Named {
    Nobody,
    Id(Uuid),
}

impl Named {
    /// `none`, or an id; anything else narrows nothing.
    pub fn parse(value: Option<&str>) -> Option<Self> {
        match value? {
            "none" => Some(Self::Nobody),
            id => id.parse().ok().map(Self::Id),
        }
    }
}

#[laravel::query]
#[derive(JsonSchema)]
pub struct KpiFilters {
    pub view: Option<KpiView>,
    #[validate(max_length(200))]
    pub q: Option<String>,
    pub sort: Option<KpiSort>,
    /// An objective's id, or `none` for the KPIs filed under no objective.
    #[validate(max_length(40))]
    pub objective: Option<String>,
    #[validate(max_length(100))]
    pub category: Option<String>,
    /// A person's id, or `none` for the KPIs nobody owns.
    #[validate(max_length(40))]
    pub owner: Option<String>,
    pub period: Option<Compare>,
    /// The web's open record; the API has an address for each.
    #[schemars(skip)]
    pub panel: Option<Uuid>,
}

impl KpiFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> KpiQuery {
        KpiQuery {
            view: self.view.unwrap_or_default(),
            search: self.q.clone(),
            sort: self.sort,
            objective: Named::parse(self.objective.as_deref()),
            category: self.category.clone(),
            owner: Named::parse(self.owner.as_deref()),
            period: self.period,
            viewer,
        }
    }
}

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route))]
pub struct NewReading {
    #[validate(required)]
    pub reading_date: Date,
    #[validate(required, min_value(-9999999999_i64), max_value(9999999999_i64))]
    pub value: Decimal,
    #[validate(max_length(2000))]
    pub note: Option<String>,
    /// KPIS-B09: the reader has seen that the date has a reading and wants this one in its place.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Clone, Debug, Default)]
pub struct KpiQuery {
    pub view: KpiView,
    pub search: Option<String>,
    pub sort: Option<KpiSort>,
    pub objective: Option<Named>,
    pub category: Option<String>,
    pub owner: Option<Named>,
    pub period: Option<Compare>,
    pub viewer: Option<ViewerScope>,
}

#[laravel::input(fills = Kpi)]
#[validate(authorize(KpiPolicy::create))]
pub struct NewKpi {
    #[validate(required, max_length(500))]
    pub name: String,
    #[serde(default)]
    pub unit: Unit,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub frequency: Frequency,
    #[validate(max_length(100))]
    pub category: Option<String>,
    /// KPIS-B06: a deleted objective keeps its KPIs, but only a live one may be chosen.
    #[validate(exists(Objective::id, filter = Objective::live()))]
    pub objective_id: Option<Uuid>,
    #[validate(exists(Person::id, filter = Person::assignable()))]
    pub owner_id: Option<Uuid>,
    #[validate(max_length(50000))]
    pub notes: Option<String>,
    /// A form sends a ticked box and leaves an unticked one out.
    #[serde(default)]
    pub reminders_enabled: bool,
}

#[laravel::input(fills = Kpi)]
#[validate(authorize(KpiPolicy::view, route))]
pub struct EditKpi {
    #[fill(skip)]
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub name: Sometimes<String>,
    pub unit: Sometimes<Unit>,
    pub direction: Sometimes<Direction>,
    pub frequency: Sometimes<Frequency>,
    #[validate(max_length(100))]
    pub category: Sometimes<Option<String>>,
    #[validate(exists(Objective::id, filter = Objective::live()))]
    pub objective_id: Sometimes<Option<Uuid>>,
    #[validate(exists(Person::id, filter = Person::assignable()))]
    pub owner_id: Sometimes<Option<Uuid>>,
    #[validate(max_length(50000))]
    pub notes: Sometimes<Option<String>>,
    pub reminders_enabled: Sometimes<bool>,
}

pub struct TargetChange {
    pub year: i32,
    pub period: i32,
    pub target_value: Option<Decimal>,
}

/// A KPI as a tile and a table row show it. The answers in `meta` are worked out on every read.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct KpiRow {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    pub unit: Unit,
    pub direction: Direction,
    pub frequency: Frequency,
    pub category: Option<String>,
    pub objective_id: Option<Uuid>,
    pub objective_name: Option<String>,
    /// KPIS-B06: the objective is in the trash; the KPI keeps naming it, as archived.
    pub objective_deleted: bool,
    #[serde(skip)]
    pub objective_order: Option<i64>,
    pub owner: Option<Owner>,
    pub sort_order: i64,
    pub reminders_enabled: bool,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    #[schemars(with = "Option<Moment>")]
    pub deleted_at: Option<Timestamp>,
    pub deleted_op_id: Option<Uuid>,
    pub meta: Meta,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "KpiReading")]
pub struct ReadingRow {
    pub id: Uuid,
    pub revision: i64,
    #[schemars(with = "Day")]
    pub reading_date: Date,
    pub value: f64,
    pub note: Option<String>,
    /// KPIS-B09: dated after today, so it is not the current reading yet.
    pub future: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "KpiTarget")]
pub struct TargetRow {
    pub id: Uuid,
    pub year: i32,
    pub period: i32,
    pub target_value: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct KpiDetail {
    #[serde(flatten)]
    pub row: KpiRow,
    pub notes: Option<String>,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    /// The newest readings, future ones included.
    pub readings: Vec<ReadingRow>,
    /// KPIS-I02: only the targets the cadence can name.
    pub targets: Vec<TargetRow>,
    /// KPIS-B03: the effective period with the one either side.
    pub periods: Vec<PeriodView>,
    /// KPIS-B05: the periods the shown readings fall in, each with its own status, for the trend's colours.
    pub history: Vec<PeriodView>,
    pub activity: Vec<audit::Activity>,
    pub comments: Vec<comments::Posted>,
    pub can_comment: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    pub can_set_targets: bool,
    /// EP-B53: how many comments a record keeps pinned, for the page to say so.
    pub max_pinned_comments: usize,
}

/// What became of a reading that was sent.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadingWrite {
    Done,
    /// KPIS-I01: the date already has a reading.
    Duplicate,
    Stale,
}

/// What became of a year's targets.
#[derive(Debug, PartialEq, Eq)]
pub enum TargetsWrite {
    Done,
    /// KPIS-I02: a period the KPI's cadence does not have.
    OutsideCadence,
    /// One period named twice.
    Repeated,
}

pub async fn list(query: &KpiQuery, page: Option<u64>) -> laravel::Result<Paginator<KpiRow>> {
    let rows = measured(MeasuredKey::from(query)).await?;

    Ok(paginate_measured(&rows, query, page))
}

/// How many KPIs each view holds under the current search, facets and compared period.
pub async fn counts(query: &KpiQuery) -> laravel::Result<HashMap<KpiView, usize>> {
    let rows = measured(MeasuredKey::from(query)).await?;

    Ok(count_measured(&rows))
}

/// KPIS-B34: how many KPIs need attention, for the sidebar.
pub async fn attention_count(viewer: Option<ViewerScope>) -> laravel::Result<usize> {
    let rows = measured(MeasuredKey {
        search: None,
        objective: None,
        category: None,
        owner: None,
        period: None,
        viewer,
    })
    .await?;

    Ok(rows
        .iter()
        .filter(|ranked| in_view(&ranked.row, KpiView::Attention))
        .count())
}

/// HOME-B20: how many KPIs needed attention as each day ended, from the readings recorded by then.
/// Targets and thresholds are today's.
pub async fn attention_trend(days: &[PastDay], viewer: Option<ViewerScope>) -> laravel::Result<Vec<u64>> {
    let at = measured_at(None).await?;
    let kpis = Kpi::query()
        .filter(Kpi::visible_to(viewer))
        .filter(Kpi::live())
        .limit(CANDIDATES)
        .get()
        .await?;

    if kpis.is_empty() {
        return Ok(vec![0; days.len()]);
    }

    let ids: Vec<Uuid> = kpis.iter().map(|kpi| kpi.id).collect();
    let mut readings: HashMap<Uuid, Vec<KpiReading>> = HashMap::new();
    for reading in status_readings(&kpis, &[], &at).await? {
        readings.entry(reading.kpi_id).or_default().push(reading);
    }
    let mut targets: HashMap<Uuid, Vec<Target>> = HashMap::new();
    for row in KpiTarget::query()
        .filter(KpiTarget::kpi_id.is_in(&ids) & KpiTarget::year.ge(i32::from(at.today.year()) - 1))
        .filter(KpiTarget::live())
        .get()
        .await?
    {
        targets.entry(row.kpi_id).or_default().push(target(&row));
    }

    let mut trend = vec![0; days.len()];

    for kpi in &kpis {
        let readings = readings.remove(&kpi.id).unwrap_or_default();
        let mut facts = Facts {
            direction: kpi.direction,
            frequency: kpi.frequency,
            readings: Vec::new(),
            targets: targets.remove(&kpi.id).unwrap_or_default(),
        };

        for (count, day) in trend.iter_mut().zip(days).filter(|(_, day)| kpi.created_at < day.end) {
            facts.readings = readings
                .iter()
                .filter(|reading| reading.created_at < day.end && reading.reading_date <= day.date)
                .map(point)
                .collect();
            let then = MeasuredAt {
                today: day.date,
                ..at.clone()
            };

            *count += u64::from(needs_attention(facts.meta(&then).status));
        }
    }

    Ok(trend)
}

fn paginate_measured(rows: &[Ranked], query: &KpiQuery, page: Option<u64>) -> Paginator<KpiRow> {
    let mut rows: Vec<&Ranked> = rows.iter().filter(|ranked| in_view(&ranked.row, query.view)).collect();

    rows.sort_by(|left, right| in_order(query.sort, left, right));

    let page = page.unwrap_or_else(pagination::current_page);
    let total = rows.len() as u64;
    let start = usize::try_from((page.max(1) - 1) * PAGE).unwrap_or(usize::MAX);
    let shown = rows
        .into_iter()
        .skip(start)
        .take(PAGE as usize)
        .map(|ranked| ranked.row.clone())
        .collect();

    Paginator::new(shown, total, PAGE, page)
}

fn count_measured(rows: &[Ranked]) -> HashMap<KpiView, usize> {
    KpiView::VARIANTS
        .iter()
        .copied()
        .map(|view| (view, rows.iter().filter(|ranked| in_view(&ranked.row, view)).count()))
        .collect()
}

pub async fn detail(mut kpi: Kpi, viewer: &User, can_comment: bool) -> laravel::Result<KpiDetail> {
    let at = measured_at(None).await?;
    kpi.load((Kpi::objective, Kpi::owner)).await?;

    // KPIS-I03: a KPI in the trash is read with the readings and targets its deletion hid.
    let hidden = kpi.deleted_at.and(kpi.deleted_op_id);
    let readings = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id))
        .filter(match hidden {
            Some(op) => KpiReading::deleted_op_id.eq(op),
            None => KpiReading::live(),
        })
        .order_by(KpiReading::reading_date.desc())
        .order_by(KpiReading::id.desc())
        .limit(READINGS_SHOWN)
        .get()
        .await?;
    let size = kpi.frequency.periods_per_year();
    let targets = KpiTarget::query()
        .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::period.le(size))
        .filter(match hidden {
            Some(op) => KpiTarget::deleted_op_id.eq(op),
            None => KpiTarget::live(),
        })
        .order_by(KpiTarget::year)
        .order_by(KpiTarget::period)
        .get()
        .await?;

    let facts = Facts {
        direction: kpi.direction,
        frequency: kpi.frequency,
        readings: readings.iter().map(point).collect(),
        targets: targets.iter().map(target).collect(),
    };
    let meta = facts.meta(&at);
    let periods = facts.periods(&at, &meta);
    let history = facts.history(&at);

    Ok(KpiDetail {
        notes: kpi.notes.clone(),
        created_at: kpi.created_at,
        readings: readings
            .into_iter()
            .map(|reading| ReadingRow {
                future: reading.reading_date > at.today,
                value: number(&reading.value),
                id: reading.id,
                revision: reading.revision,
                reading_date: reading.reading_date,
                note: reading.note,
            })
            .collect(),
        targets: targets
            .into_iter()
            .map(|target| TargetRow {
                target_value: number(&target.target_value),
                id: target.id,
                year: target.year,
                period: target.period,
            })
            .collect(),
        periods,
        history,
        activity: audit::history(kpi.id, kpi.created_at, "", Vec::new()).await?,
        comments: comments::list("kpi", kpi.id, viewer).await?,
        can_comment,
        can_edit: viewer.can(KpiPolicy::update, &kpi).await?,
        can_delete: viewer.can(KpiPolicy::delete, &kpi).await?,
        can_set_targets: viewer.can(KpiPolicy::set_targets, &kpi).await?,
        max_pinned_comments: comments::max_pinned(),
        row: KpiRow::of(kpi, meta),
    })
}

/// KPIS-B07: the categories in use on KPIs not in the trash.
pub async fn categories(viewer: Option<ViewerScope>) -> laravel::Result<Vec<String>> {
    let named = Kpi::query()
        .filter(Kpi::live() & Kpi::category.is_not_null())
        .filter(Kpi::visible_to(viewer))
        .distinct()
        .order_by(Kpi::category)
        .pluck(Kpi::category)
        .await?;

    Ok(named.into_iter().flatten().collect())
}

pub async fn create(user: &User, mut input: NewKpi) -> laravel::Result<Kpi> {
    if input.owner_id.is_none() && !user.sees_all() {
        input.owner_id = user.linked_person_id().await?;
    }

    let kpi = db::transaction(async |_| {
        let last: Option<i64> = Kpi::query().max(Kpi::sort_order).await?;
        let search_text = search_text(&input.name, input.category.as_deref(), input.notes.as_deref());

        create!(Kpi {
            search_text,
            sort_order: last.map_or(0, |order| order + 1),
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await
    })
    .await?;

    embeddings::mark_dirty(EmbeddingEntity::Kpi, kpi.id).await?;

    Ok(kpi)
}

/// Whether the edit was saved: `false` means the record has changed since the reader loaded it.
pub async fn update(user: &User, kpi: &Kpi, input: EditKpi) -> laravel::Result<bool> {
    let kept = |sent: &Sometimes<Option<String>>, current: &Option<String>| match sent.present() {
        Some(value) => value.clone(),
        None => current.clone(),
    };
    let name = input.name.present().unwrap_or(&kpi.name);
    let category = kept(&input.category, &kpi.category);
    let notes = kept(&input.notes, &kpi.notes);

    let save = at_revision(kpi, input.revision)
        .filter(Kpi::live())
        .update()
        .fill(&input)
        .increment(Kpi::revision, 1)
        .updated_by(user.id)
        .search_text(search_text(name, category.as_deref(), notes.as_deref()));

    let changed = changes(kpi, &input).await?;

    // Nothing changed: the record keeps its revision and who last touched it.
    if changed.is_empty() {
        return Ok(true);
    }

    let saved = db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(false);
        }

        for (action, diff) in changed {
            audit::record_diff(user, action, kpi.id, diff).await?;
        }

        Ok(true)
    })
    .await?;

    if saved {
        embeddings::mark_dirty(EmbeddingEntity::Kpi, kpi.id).await?;
    }

    Ok(saved)
}

pub async fn delete(user: &User, kpi: &Kpi, revision: i64, op: Uuid) -> laravel::Result<bool> {
    let now = laravel::now();
    let delete = at_revision(kpi, revision)
        .filter(Kpi::live())
        .update()
        .increment(Kpi::revision, 1)
        .deleted_at(now.clone())
        .deleted_op_id(op)
        .updated_by(user.id);

    let deleted = db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        // KPIS-I03: the readings and targets are hidden under the same operation, so its restore
        // brings back exactly the rows it hid and leaves the ones deleted earlier alone.
        KpiReading::query()
            .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
            .update()
            .deleted_at(now.clone())
            .deleted_op_id(op)
            .await?;
        KpiTarget::query()
            .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::live())
            .update()
            .deleted_at(now.clone())
            .deleted_op_id(op)
            .await?;

        audit::record_diff(
            user,
            "kpi.deleted",
            kpi.id,
            audit::Changes::new()
                .named(&kpi.name)
                .removed("name", Some(kpi.name.clone())),
        )
        .await?;

        Ok(true)
    })
    .await?;

    if deleted {
        embeddings::delete_for(EmbeddingEntity::Kpi, &[kpi.id]).await?;
    }

    Ok(deleted)
}

pub async fn restore(user: &User, kpi: &Kpi, revision: i64, op: Uuid) -> laravel::Result<bool> {
    let restore = at_revision(kpi, revision)
        .filter(Kpi::trashed() & Kpi::deleted_op_id.eq(op))
        .update()
        .increment(Kpi::revision, 1)
        .deleted_at(None::<Timestamp>)
        .deleted_op_id(None::<Uuid>)
        .updated_by(user.id);

    let restored = db::transaction(async |_| {
        if restore.await? == 0 {
            return Ok(false);
        }

        KpiReading::query()
            .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::deleted_op_id.eq(op))
            .update()
            .deleted_at(None::<Timestamp>)
            .deleted_op_id(None::<Uuid>)
            .await?;
        KpiTarget::query()
            .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::deleted_op_id.eq(op))
            .update()
            .deleted_at(None::<Timestamp>)
            .deleted_op_id(None::<Uuid>)
            .await?;

        audit::record(user, "kpi.restored", kpi.id, None).await?;

        Ok(true)
    })
    .await?;

    if restored {
        embeddings::mark_dirty(EmbeddingEntity::Kpi, kpi.id).await?;
    }

    Ok(restored)
}

/// KPIS-B27: the measures named take the places they held, in their new order, so a measure
/// outside the request never moves. `false` when one of them is no longer a live KPI.
pub async fn reorder(user: &User, ids: &[Uuid]) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let held = Kpi::query().filter(Kpi::id.is_in(ids) & Kpi::live()).get().await?;

        if held.len() != ids.len() {
            return Ok(false);
        }

        let mut places: Vec<i64> = held.iter().map(|kpi| kpi.sort_order).collect();
        places.sort_unstable();

        for (id, place) in ids.iter().zip(places) {
            let moved = held.iter().any(|kpi| kpi.id == *id && kpi.sort_order != place);

            if moved {
                Kpi::query().filter(Kpi::id.eq(*id)).update().sort_order(place).await?;
                audit::record(user, "kpi.reordered", *id, None).await?;
            }
        }

        Ok(true)
    })
    .await
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<KpiDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(kpi) = Kpi::find(id).await? else {
        return Ok(None);
    };

    if !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(None);
    }

    let can_comment = user.can(KpiPolicy::comment, &kpi).await?;

    detail(kpi, user, can_comment).await.map(Some)
}

/// Authorized KPI reading creation shared by the web handler and the MCP connector (MCP-B18).
pub async fn record_reading(user: &User, kpi: &Kpi, input: NewReading) -> laravel::Result<()> {
    user.authorize(KpiPolicy::record_reading, kpi).await?;

    if input.reading_date.year() < FIRST_YEAR {
        invalid!(reading_date => "too_early");
    }

    settle_reading(add_reading(user, kpi, input.reading_date, input.value, input.note, input.overwrite).await?)
}

pub fn settle_reading(write: ReadingWrite) -> laravel::Result<()> {
    match write {
        ReadingWrite::Done => Ok(()),
        ReadingWrite::Duplicate => invalid!(reading_date => "duplicate"),
        ReadingWrite::Stale => invalid!(revision => "conflict"),
    }
}

/// KPIS-B09.
async fn add_reading(
    user: &User,
    kpi: &Kpi,
    reading_date: Date,
    value: Decimal,
    note: Option<String>,
    overwrite: bool,
) -> laravel::Result<ReadingWrite> {
    let value = value.round(4);

    // KPIS-I01: read and written in one transaction, so two readings of one date cannot both miss the other.
    db::transaction(async |_| {
        let before = status(kpi).await?;
        let existing = KpiReading::query()
            .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(reading_date) & KpiReading::live())
            .first()
            .await?;

        match existing {
            Some(_) if !overwrite => return Ok(ReadingWrite::Duplicate),
            Some(reading) => {
                KpiReading::query()
                    .filter(KpiReading::id.eq(reading.id))
                    .update()
                    .increment(KpiReading::revision, 1)
                    .value(value)
                    .note(note)
                    .updated_by(user.id)
                    .await?;
                audit_reading(user, kpi, "kpi.reading_changed", &reading).await?;
            }
            None => {
                let reading = create!(KpiReading {
                    kpi_id: kpi.id,
                    reading_date: reading_date,
                    value: value,
                    note: note,
                    created_by: user.id,
                    updated_by: user.id,
                })
                .await?;
                audit_reading(user, kpi, "kpi.reading_added", &reading).await?;
            }
        }

        KpiReadingRecorded { kpi_id: kpi.id }.dispatch().await?;
        follow_status(user, kpi, before).await?;

        Ok(ReadingWrite::Done)
    })
    .await
}

/// ADMIN-B81: the entry says which reading it is about, named by its date.
async fn audit_reading(user: &User, kpi: &Kpi, action: &str, reading: &KpiReading) -> laravel::Result<()> {
    let about = audit::Reference::new(reading.id, reading.reading_date.to_string());

    audit::record_diff(
        user,
        action,
        kpi.id,
        audit::Changes::new().named(&kpi.name).about("reading", [about]),
    )
    .await
}

pub async fn edit_reading(
    user: &User,
    kpi: &Kpi,
    reading: &KpiReading,
    revision: i64,
    note: Option<Option<String>>,
) -> laravel::Result<ReadingWrite> {
    let mut save = KpiReading::query()
        .filter(KpiReading::id.eq(reading.id) & KpiReading::revision.eq(revision) & KpiReading::live())
        .update()
        .increment(KpiReading::revision, 1)
        .updated_by(user.id);

    if let Some(note) = note {
        save = save.note(note);
    }

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(ReadingWrite::Stale);
        }

        audit_reading(user, kpi, "kpi.reading_changed", reading).await?;

        Ok(ReadingWrite::Done)
    })
    .await
}

pub async fn remove_reading(user: &User, kpi: &Kpi, reading: &KpiReading) -> laravel::Result<()> {
    db::transaction(async |_| {
        let before = status(kpi).await?;
        let removed = KpiReading::query()
            .filter(KpiReading::id.eq(reading.id) & KpiReading::live())
            .update()
            .increment(KpiReading::revision, 1)
            .deleted_at(laravel::now())
            .deleted_op_id(laravel::str::uuid7())
            .updated_by(user.id)
            .await?;

        // A request that arrives twice has nothing left to remove, and must not audit the first one again.
        if removed > 0 {
            audit_reading(user, kpi, "kpi.reading_removed", reading).await?;
            follow_status(user, kpi, before).await?;
        }

        Ok(())
    })
    .await
}

/// A target as it is stored, or nothing when the text is not a figure a target may hold.
pub fn target_amount(text: &str) -> Option<Decimal> {
    text.trim()
        .parse::<Decimal>()
        .ok()
        .filter(|value| (Decimal::from(-9_999_999_999_i64)..=Decimal::from(9_999_999_999_i64)).contains(value))
        .map(|value| value.round(4))
}

/// KPIS-B08: a year's targets in one write. A figure sets its period's target; an empty one takes it back.
pub async fn set_targets(user: &User, kpi: &Kpi, items: Vec<TargetChange>) -> laravel::Result<TargetsWrite> {
    let size = kpi.frequency.periods_per_year();

    if items.iter().any(|item| item.period > size) {
        return Ok(TargetsWrite::OutsideCadence);
    }

    let mut named: Vec<(i32, i32)> = items.iter().map(|item| (item.year, item.period)).collect();
    named.sort_unstable();
    named.dedup();

    if named.len() != items.len() {
        return Ok(TargetsWrite::Repeated);
    }

    db::transaction(async |_| {
        let before = status(kpi).await?;
        let mut changed = Vec::new();

        for item in items {
            let named = |id| audit::Reference::new(id, format!("{}/{}", item.year, item.period));
            let held = || {
                KpiTarget::query().filter(
                    KpiTarget::kpi_id.eq(kpi.id)
                        & KpiTarget::year.eq(item.year)
                        & KpiTarget::period.eq(item.period)
                        & KpiTarget::live(),
                )
            };

            match item.target_value {
                None => {
                    let target = held().first().await?;
                    let removed = held()
                        .update()
                        .deleted_at(laravel::now())
                        .deleted_op_id(laravel::str::uuid7())
                        .await?;

                    changed.extend(target.filter(|_| removed > 0).map(|target| named(target.id)));
                }
                Some(value) => {
                    let value = value.round(4);

                    match held().first().await? {
                        Some(target) if target.target_value == value => {}
                        Some(target) => {
                            held().update().target_value(value).await?;
                            changed.push(named(target.id));
                        }
                        None => {
                            let target = create!(KpiTarget {
                                kpi_id: kpi.id,
                                year: item.year,
                                period: item.period,
                                target_value: value,
                                created_by: user.id,
                            })
                            .await?;
                            changed.push(named(target.id));
                        }
                    }
                }
            }
        }

        // History names a change, not a press of the button.
        if !changed.is_empty() {
            audit::record_diff(
                user,
                "kpi.targets_changed",
                kpi.id,
                audit::Changes::new().named(&kpi.name).about("target", changed),
            )
            .await?;
            follow_status(user, kpi, before).await?;
        }

        Ok(TargetsWrite::Done)
    })
    .await
}

/// A row with its severity as of today's own reading, which the "needs attention first" order holds
/// to so that comparing against another period never reshuffles it (KPIS-B26).
struct Ranked {
    row: KpiRow,
    rank: i64,
}

impl KpiRow {
    fn of(kpi: Kpi, meta: Meta) -> Self {
        let objective = kpi.objective.try_loaded().and_then(Option::as_ref);

        Self {
            objective_name: objective.map(|objective| objective.name.clone()),
            objective_deleted: objective.is_some_and(|objective| objective.deleted_at.is_some()),
            objective_order: objective.map(|objective| objective.sort_order),
            owner: kpi.owner.try_loaded().and_then(Option::as_ref).map(|owner| Owner {
                id: owner.id,
                name: owner.name().to_owned(),
                full_name: owner.full_name.clone(),
                color_hue: owner.color_hue,
                initials: owner.initials.clone(),
                deleted: owner.deleted_at.is_some(),
            }),
            id: kpi.id,
            revision: kpi.revision,
            name: kpi.name,
            unit: kpi.unit,
            direction: kpi.direction,
            frequency: kpi.frequency,
            category: kpi.category,
            objective_id: kpi.objective_id,
            sort_order: kpi.sort_order,
            reminders_enabled: kpi.reminders_enabled,
            updated_at: kpi.updated_at,
            deleted_at: kpi.deleted_at,
            deleted_op_id: kpi.deleted_op_id,
            meta,
        }
    }
}

/// NOTIF-B17: a write that moves a KPI into or out of off target says so, once it is saved.
async fn follow_status(user: &User, kpi: &Kpi, before: Status) -> laravel::Result<()> {
    match (before == Status::OffTarget, status(kpi).await? == Status::OffTarget) {
        (false, true) => {
            KpiWentOffTarget {
                kpi_id: kpi.id,
                actor_id: user.id,
            }
            .dispatch()
            .await
        }
        (true, false) => KpiLeftOffTarget { kpi_id: kpi.id }.dispatch().await,
        _ => Ok(()),
    }
}

/// The status the scorecard shows for this KPI today.
async fn status(kpi: &Kpi) -> laravel::Result<Status> {
    let at = measured_at(None).await?;
    let readings = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::live() & KpiReading::reading_date.le(at.today))
        .get()
        .await?;
    let targets = KpiTarget::query()
        .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::live())
        .get()
        .await?;

    let facts = Facts {
        direction: kpi.direction,
        frequency: kpi.frequency,
        readings: readings.iter().map(point).collect(),
        targets: targets.iter().map(target).collect(),
    };

    Ok(facts.meta(&at).status)
}

async fn measured_at(period: Option<Compare>) -> laravel::Result<MeasuredAt> {
    Ok(MeasuredAt {
        today: today()?,
        thresholds: thresholds().await?,
        offset: Compare::offset(period),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MeasuredKey {
    search: Option<String>,
    objective: Option<Named>,
    category: Option<String>,
    owner: Option<Named>,
    period: Option<Compare>,
    viewer: Option<ViewerScope>,
}

impl From<&KpiQuery> for MeasuredKey {
    fn from(query: &KpiQuery) -> Self {
        Self {
            search: query.search.clone(),
            objective: query.objective,
            category: query.category.clone(),
            owner: query.owner,
            period: query.period,
            viewer: query.viewer,
        }
    }
}

/// KPIS-B26: a status is a function of today's date and the thresholds, not of a column, so the
/// candidates are read once per request and every status, count and order is worked out from them here.
#[laravel::once]
async fn measured(key: MeasuredKey) -> laravel::Result<Arc<Vec<Ranked>>> {
    let at = measured_at(key.period).await?;
    let candidates = async |state| {
        narrowed(&key)
            .filter(state)
            .order_by(db::raw!("lower(name)"))
            .order_by(Kpi::id)
            .limit(CANDIDATES)
            .with((Kpi::objective, Kpi::owner))
            .get()
            .await
    };

    let mut kpis = candidates(Kpi::live()).await?;
    kpis.extend(candidates(Kpi::trashed()).await?);

    if kpis.is_empty() {
        return Ok(Arc::new(Vec::new()));
    }

    let kpi_ids: Vec<Uuid> = kpis.iter().map(|kpi| kpi.id).collect();
    // KPIS-I03: a KPI in the trash is read with what its deletion hid, and nothing removed before it.
    let hidden: Vec<Uuid> = kpis
        .iter()
        .filter_map(|kpi| kpi.deleted_at.and(kpi.deleted_op_id))
        .collect();

    let mut readings: HashMap<Uuid, Vec<Point>> = HashMap::new();
    for reading in status_readings(&kpis, &hidden, &at).await? {
        readings.entry(reading.kpi_id).or_default().push(point(&reading));
    }

    let mut targets: HashMap<Uuid, Vec<Target>> = HashMap::new();
    for row in KpiTarget::query()
        .filter(KpiTarget::kpi_id.is_in(&kpi_ids) & KpiTarget::year.ge(i32::from(at.today.year()) - 1))
        .filter(match hidden.is_empty() {
            true => KpiTarget::live(),
            false => KpiTarget::live() | KpiTarget::deleted_op_id.is_in(&hidden),
        })
        .get()
        .await?
    {
        targets.entry(row.kpi_id).or_default().push(target(&row));
    }

    Ok(Arc::new(
        kpis.into_iter()
            .map(|kpi| {
                let facts = Facts {
                    direction: kpi.direction,
                    frequency: kpi.frequency,
                    readings: readings.remove(&kpi.id).unwrap_or_default(),
                    targets: targets.remove(&kpi.id).unwrap_or_default(),
                };
                let meta = facts.meta(&at);
                let rank = if at.offset == 0 {
                    severity(meta.status)
                } else {
                    severity(
                        facts
                            .meta(&MeasuredAt {
                                offset: 0,
                                ..at.clone()
                            })
                            .status,
                    )
                };

                Ranked {
                    row: KpiRow::of(kpi, meta),
                    rank,
                }
            })
            .collect(),
    ))
}

/// The readings a status is worked out from (`Facts::meta`): everything since the start of last
/// year, which holds this period and the one before at every cadence, plus the latest older reading
/// for any KPI that has none covering the evaluated period (for example unread KPIs, or a KPI with
/// a new reading this year viewed under `period=previous` across a year gap).
async fn status_readings(kpis: &[Kpi], hidden: &[Uuid], at: &MeasuredAt) -> laravel::Result<Vec<KpiReading>> {
    let since = Date::new(at.today.year() - 1, 1, 1).expect("1 January is a date");
    let kpi_ids: Vec<Uuid> = kpis.iter().map(|kpi| kpi.id).collect();
    let visible = |table: &str| {
        let live = db::col(format!("{table}.deleted_at")).is_null();
        match hidden.is_empty() {
            true => live,
            false => live | db::col(format!("{table}.deleted_op_id")).is_in(hidden),
        }
    };
    let of = |ids: &[Uuid]| {
        KpiReading::query()
            .filter(KpiReading::kpi_id.is_in(ids) & KpiReading::reading_date.le(at.today))
            .filter(visible("kpi_readings"))
    };

    let mut readings = of(&kpi_ids).filter(KpiReading::reading_date.ge(since)).get().await?;

    // A KPI needs its latest reading before `since` when none of the loaded readings falls on or
    // before the evaluated period (today's period for current/next, or the previous period when
    // comparing against `period=previous`).
    let frequency: HashMap<Uuid, Frequency> = kpis.iter().map(|kpi| (kpi.id, kpi.frequency)).collect();
    let shift = at.offset.min(0);
    let mut covered: HashSet<Uuid> = HashSet::new();
    for reading in &readings {
        if let Some(&freq) = frequency.get(&reading.kpi_id) {
            let cutoff = Period::of(at.today, freq).shift(shift, freq).index(freq);
            if Period::of(reading.reading_date, freq).index(freq) <= cutoff {
                covered.insert(reading.kpi_id);
            }
        }
    }

    let need_older: Vec<Uuid> = kpi_ids.into_iter().filter(|id| !covered.contains(id)).collect();
    if !need_older.is_empty() {
        let newer = db::table("kpi_readings as newer")
            .filter(db::col("newer.kpi_id").eq(db::col("kpi_readings.kpi_id")))
            .filter(db::col("newer.reading_date").gt(db::col("kpi_readings.reading_date")))
            .filter(db::col("newer.reading_date").lt(since))
            .filter(visible("newer"));

        readings.extend(
            of(&need_older)
                .filter(KpiReading::reading_date.lt(since) & !db::exists(newer))
                .get()
                .await?,
        );
    }

    Ok(readings)
}

fn in_view(row: &KpiRow, view: KpiView) -> bool {
    let status = row.meta.status;

    if view == KpiView::Trash {
        return row.deleted_at.is_some();
    }
    if row.deleted_at.is_some() {
        return false;
    }

    match view {
        KpiView::All => true,
        KpiView::Attention => needs_attention(status),
        KpiView::OnTarget => status == Status::OnTarget,
        KpiView::NearTarget => status == Status::NearTarget,
        KpiView::OffTarget => status == Status::OffTarget,
        KpiView::NoData => status == Status::NoData,
        KpiView::Stale => status == Status::Stale,
        KpiView::NoTarget => status == Status::NoTarget,
        KpiView::Trash => false,
    }
}

/// KPIS-B07, KPIS-B27: the scorecard's own order files each measure under its objective, in the
/// order Administration sets for them, unfiled last, and then follows the order the workspace
/// moved the measures into. "Needs attention first" puts severity first inside each objective.
fn in_order(sort: Option<KpiSort>, left: &Ranked, right: &Ranked) -> Ordering {
    let (a, b) = (&left.row, &right.row);
    let named = || a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id));
    let filed = || {
        (a.objective_id.is_none(), a.objective_order, a.objective_id).cmp(&(
            b.objective_id.is_none(),
            b.objective_order,
            b.objective_id,
        ))
    };

    match sort {
        Some(KpiSort::Name) => named(),
        Some(KpiSort::Status) => severity(a.meta.status).cmp(&severity(b.meta.status)).then_with(named),
        Some(KpiSort::Change) => match (a.meta.percent_change, b.meta.percent_change) {
            (Some(a), Some(b)) => b.total_cmp(&a),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
        .then_with(named),
        Some(KpiSort::Attention) => filed().then(left.rank.cmp(&right.rank)).then_with(named),
        None => filed().then(a.sort_order.cmp(&b.sort_order)).then_with(named),
    }
}

/// What a save changes, one audit action a field, so History says what was edited.
async fn changes(kpi: &Kpi, input: &EditKpi) -> laravel::Result<Vec<(&'static str, audit::Changes)>> {
    let mut out = Vec::new();
    let title = input.name.present().unwrap_or(&kpi.name);
    let named = || audit::Changes::new().named(title);

    if let Some(next) = input.name.present()
        && *next != kpi.name
    {
        out.push((
            "kpi.name_changed",
            named().diff("name", Some(kpi.name.clone()), Some(next.clone())),
        ));
    }
    if let Some(next) = input.unit.present()
        && *next != kpi.unit
    {
        out.push((
            "kpi.unit_changed",
            named().diff("unit", audit::label(&kpi.unit), audit::label(next)),
        ));
    }
    if let Some(next) = input.direction.present()
        && *next != kpi.direction
    {
        out.push((
            "kpi.direction_changed",
            named().diff("direction", audit::label(&kpi.direction), audit::label(next)),
        ));
    }
    if let Some(next) = input.frequency.present()
        && *next != kpi.frequency
    {
        out.push((
            "kpi.frequency_changed",
            named().diff("frequency", audit::label(&kpi.frequency), audit::label(next)),
        ));
    }
    if let Some(next) = input.category.present()
        && *next != kpi.category
    {
        out.push((
            "kpi.category_changed",
            named().diff("category", kpi.category.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.objective_id.present()
        && *next != kpi.objective_id
    {
        let from = audit::objective(kpi.objective_id).await?;
        let to = audit::objective(*next).await?;
        out.push(("kpi.objective_changed", named().reference("objective", from, to)));
    }
    if let Some(next) = input.owner_id.present()
        && *next != kpi.owner_id
    {
        let from = audit::person(kpi.owner_id).await?;
        let to = audit::person(*next).await?;
        out.push(("kpi.owner_changed", named().reference("owner", from, to)));
    }
    if let Some(next) = input.notes.present()
        && *next != kpi.notes
    {
        out.push((
            "kpi.notes_changed",
            named().diff("notes", kpi.notes.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.reminders_enabled.present()
        && *next != kpi.reminders_enabled
    {
        out.push((
            "kpi.reminders_changed",
            named().diff(
                "reminders_enabled",
                audit::label(&kpi.reminders_enabled),
                audit::label(next),
            ),
        ));
    }

    Ok(out)
}

fn at_revision(kpi: &Kpi, revision: i64) -> Builder<Kpi> {
    Kpi::query().filter(Kpi::id.eq(kpi.id) & Kpi::revision.eq(revision))
}

fn narrowed(query: &MeasuredKey) -> Builder<Kpi> {
    let phrase = query.search.as_deref().map(|search| normalize(search.trim()));

    Kpi::query()
        .filter(Kpi::visible_to(query.viewer))
        .filter(
            phrase
                .filter(|phrase| !phrase.is_empty())
                .map(|phrase| Kpi::search_text.contains(phrase)),
        )
        .filter(query.objective.map(|objective| match objective {
            Named::Nobody => Kpi::objective_id.is_null(),
            Named::Id(id) => Kpi::objective_id.eq(id),
        }))
        .filter(Kpi::category.eq_if_some(query.category.as_deref()))
        .filter(query.owner.map(|owner| match owner {
            Named::Nobody => Kpi::owner_id.is_null(),
            Named::Id(id) => Kpi::owner_id.eq(id),
        }))
}

/// Stored exactly, worked on and shown as the number the page carries.
fn number(value: &Decimal) -> f64 {
    value.to_f64().unwrap_or_default()
}

fn point(reading: &KpiReading) -> Point {
    Point {
        date: reading.reading_date,
        value: reading.value.clone(),
    }
}

fn target(row: &KpiTarget) -> Target {
    Target {
        year: row.year,
        period: row.period,
        value: row.target_value.clone(),
    }
}
