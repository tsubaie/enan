use app::actions::mobile::{APP, SCOPE};
use app::actions::settings;
use app::http::handlers::{api_home, api_task_completions, api_task_reopenings, api_tasks, assignees, me};
use app::jobs::PurgeConnections;
use app::models::{AuditEntry, Committee, IdempotencyKey, Person, Task, TaskCompletion, TaskStatus, User};
use laravel::auth::PersonalAccessToken;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

const FIRST: &str = "0195c1f0-0000-7000-8000-000000000001";
const SECOND: &str = "0195c1f0-0000-7000-8000-000000000002";
const OP: &str = "0195c1f0-0000-7000-8000-000000000003";

/// A signed-in phone.
struct Phone<'a> {
    app: &'a Application,
    token: String,
}

impl<'a> Phone<'a> {
    async fn of(app: &'a Application, user: &User) -> laravel::Result<Self> {
        let token = PersonalAccessToken::create(user, "iPhone").scopes([SCOPE]).await?;

        Ok(Self {
            app,
            token: token.plain_text().to_owned(),
        })
    }

    async fn get(&self, path: impl AsRef<str>) -> TestResponse {
        self.app.get(path.as_ref()).token(&self.token).await
    }

    async fn edit(&self, task: &Task, key: &str, body: Value) -> laravel::Result<TestResponse> {
        Ok(self
            .app
            .patch(route!(api_tasks::update, task)?)
            .token(&self.token)
            .header("idempotency-key", key)
            .json(body)
            .await)
    }

    async fn complete(&self, task: &Task, key: &str, body: Value) -> laravel::Result<TestResponse> {
        Ok(self
            .app
            .post(route!(api_task_completions::store, task)?)
            .token(&self.token)
            .header("idempotency-key", key)
            .json(body)
            .await)
    }

    async fn undo(&self, task: &Task, key: &str) -> laravel::Result<TestResponse> {
        Ok(self
            .app
            .delete(route!(api_task_completions::destroy, task)?)
            .token(&self.token)
            .header("idempotency-key", key)
            .json(json!({ "op": OP }))
            .await)
    }

    async fn reopen(&self, task: &Task, key: &str, revision: i64) -> laravel::Result<TestResponse> {
        Ok(self
            .app
            .post(route!(api_task_reopenings::store, task)?)
            .token(&self.token)
            .header("idempotency-key", key)
            .json(json!({ "revision": revision }))
            .await)
    }
}

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

fn noon_in_riyadh() -> laravel::Result<laravel::time::Timestamp> {
    Ok(laravel::time::civil::date(2026, 12, 8)
        .at(12, 0, 0, 0)
        .in_tz("Asia/Riyadh")?
        .timestamp())
}

#[laravel::test]
async fn mobile_b15_me_says_who_is_signed_in_and_what_the_app_may_offer(app: Application) -> laravel::Result<()> {
    settings::write(None, "workspace.timezone", &json!("Asia/Riyadh")).await?;
    // Half past midnight in Riyadh, and still the day before in UTC.
    app.travel_to(
        laravel::time::civil::date(2026, 12, 9)
            .at(0, 30, 0, 0)
            .in_tz("Asia/Riyadh")?
            .timestamp(),
    );
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory().named("Noura Salem") { user_id: member.id }).await?;

    Phone::of(&app, &member)
        .await?
        .get(route!(me::show)?)
        .await
        .assert_ok()
        .assert_json_path("id", member.id)
        .assert_json_path("email", &member.email)
        .assert_json_path("person.id", person.id)
        .assert_json_path("can", json!({ "see_all": false, "administer": false }))
        .assert_json_path("features", json!({ "ai": false, "assistant": false }))
        .assert_json_path("workspace.timezone", "Asia/Riyadh")
        .assert_json_path("workspace.today", "2026-12-09")
        .assert_json_path("workspace.day_ends_at", 18);

    let admin = User::factory().admin().create().await?;
    Phone::of(&app, &admin)
        .await?
        .get(route!(me::show)?)
        .await
        .assert_json_path("person", Value::Null)
        .assert_json_path("can", json!({ "see_all": true, "administer": true }));

    Ok(())
}

#[laravel::test]
async fn mobile_b16_home_has_the_tasks_of_each_day_that_the_member_may_see(app: Application) -> laravel::Result<()> {
    settings::write(None, "workspace.timezone", &json!("Asia/Riyadh")).await?;
    app.travel_to(noon_in_riyadh()?);
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory() { user_id: member.id }).await?;
    let today = laravel::time::civil::date(2026, 12, 8);
    let on = |days: i64| today.saturating_add(days.days());

    let last = Task::factory().due(on(6)).owned_by(&person).create().await?;
    let first = Task::factory().due(today).owned_by(&person).create().await?;
    Task::factory().subtask_of(&first).create().await?;
    for not_shown in [
        Task::factory().due(on(7)).owned_by(&person),
        Task::factory().due(on(-1)).owned_by(&person),
        Task::factory().due(today).owned_by(&person).completed(),
        Task::factory().due(today),
    ] {
        not_shown.create().await?;
    }

    Phone::of(&app, &member)
        .await?
        .get(route!(api_home::show)?)
        .await
        .assert_ok()
        .assert_json_path("date", "2026-12-08")
        .assert_json_path("today.count", 1)
        .assert_json_path("overdue.count", 1)
        .assert_json_path("week.0.count", 1)
        .assert_json_path("week.6.count", 1)
        .assert_json_count_at("week_tasks", 2)
        .assert_json_path("week_tasks.0.id", first.id)
        .assert_json_path("week_tasks.0.subtasks", json!({ "done": 0, "total": 1 }))
        .assert_json_path("week_tasks.1.id", last.id);

    Ok(())
}

#[laravel::test]
async fn mobile_b17_a_member_reads_the_tasks_they_may_see_and_no_other(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let own = create!(Task::factory() { created_by: member.id }).await?;
    let hidden = Task::factory().create().await?;
    let assignable = Person::factory().assignable().create().await?;
    Person::factory().create().await?;
    let phone = Phone::of(&app, &member).await?;

    phone
        .get(format!("{}?view=all", route!(api_tasks::index)?))
        .await
        .assert_ok()
        .assert_json_path("view", "all")
        .assert_json_path("counts.all", 1)
        .assert_json_path("tasks.total", 1)
        .assert_json_path("tasks.last_page", 1)
        .assert_json_path("tasks.data.0.id", own.id);
    phone
        .get(route!(api_tasks::show, &own)?)
        .await
        .assert_ok()
        .assert_json_path("revision", 1)
        .assert_json_path("can_edit", true);
    phone.get(route!(api_tasks::show, &hidden)?).await.assert_not_found();
    phone
        .edit(&hidden, FIRST, json!({ "revision": 1, "title": "Mine now" }))
        .await?
        .assert_not_found();
    phone
        .complete(&hidden, FIRST, json!({ "revision": 1, "op": OP }))
        .await?
        .assert_not_found();
    phone.reopen(&hidden, FIRST, 1).await?.assert_not_found();
    phone.undo(&hidden, FIRST).await?.assert_not_found();
    assert_eq!(reloaded(&hidden).await?.revision, 1);

    phone
        .get(route!(assignees::index)?)
        .await
        .assert_json_count(1)
        .assert_json_path("0.id", assignable.id);

    Ok(())
}

#[laravel::test]
async fn mobile_b17_the_list_has_pages(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().count(21).create().await?;

    Phone::of(&app, &user)
        .await?
        .get(format!("{}?view=all&page=2", route!(api_tasks::index)?))
        .await
        .assert_json_path("tasks.current_page", 2)
        .assert_json_path("tasks.last_page", 2)
        .assert_json_path("counts.all", 21)
        .assert_json_count_at("tasks.data", 1);

    Ok(())
}

#[laravel::test]
async fn mobile_b18_an_edit_changes_what_was_sent_and_answers_with_the_task(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().assignable().create().await?;
    let task = create!(Task::factory() { description: "Keep me" }).await?;
    let phone = Phone::of(&app, &user).await?;

    phone
        .edit(
            &task,
            FIRST,
            json!({ "revision": 1, "due_date": "2026-12-20", "priority": "high", "owner_id": owner.id }),
        )
        .await?
        .assert_ok()
        .assert_json_path("revision", 2)
        .assert_json_path("due_date", "2026-12-20")
        .assert_json_path("priority", "high")
        .assert_json_path("owner.id", owner.id)
        .assert_json_path("description", "Keep me");
    let entry = AuditEntry::query()
        .filter(AuditEntry::action.eq("task.priority_changed"))
        .first_or_fail()
        .await?;
    assert_eq!(entry.via.as_deref(), Some(APP));

    // Made on what the phone saw before: refused, and nothing changes.
    phone
        .edit(&task, SECOND, json!({ "revision": 1, "title": "Too late" }))
        .await?
        .assert_unprocessable()
        .assert_json_path("errors.revision", ["conflict"]);
    assert_eq!(reloaded(&task).await?.title, task.title);

    Ok(())
}

#[laravel::test]
async fn mobile_b19_completing_undoing_and_reopening(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().status(TaskStatus::WaitingOn).create().await?;
    Task::factory().subtask_of(&task).count(2).create().await?;
    let phone = Phone::of(&app, &user).await?;

    phone
        .complete(&task, FIRST, json!({ "revision": 1, "op": OP }))
        .await?
        .assert_unprocessable()
        .assert_json_path("errors.subtasks", ["rule_violation"])
        .assert_json_path("open_subtasks", 2);
    assert_eq!(IdempotencyKey::query().count().await?, 0);

    phone
        .complete(&task, FIRST, json!({ "revision": 1, "op": OP, "force": true }))
        .await?
        .assert_ok()
        .assert_json_path("status", "completed")
        .assert_json_path("revision", 2);
    phone
        .undo(&task, SECOND)
        .await?
        .assert_ok()
        .assert_json_path("status", "waiting_on")
        .assert_json_path("revision", 3);

    let done = Task::factory().completed().create().await?;
    phone
        .reopen(&done, "0195c1f0-0000-7000-8000-000000000004", 1)
        .await?
        .assert_ok()
        .assert_json_path("status", "next_action");

    Ok(())
}

#[laravel::test]
async fn mobile_b20_every_edit_sent_twice_happens_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let phone = Phone::of(&app, &user).await?;
    let key = |number: u8| format!("0195c1f0-0000-7000-8000-0000000000{number:02}");

    for _ in 0..2 {
        phone
            .edit(&task, &key(11), json!({ "revision": 1, "title": "Once" }))
            .await?
            .assert_ok()
            .assert_json_path("title", "Once")
            .assert_json_path("revision", 2);
    }
    for _ in 0..2 {
        phone
            .complete(&task, &key(12), json!({ "revision": 2, "op": OP }))
            .await?
            .assert_ok()
            .assert_json_path("revision", 3);
    }
    for _ in 0..2 {
        phone
            .undo(&task, &key(13))
            .await?
            .assert_ok()
            .assert_json_path("revision", 4);
    }
    let done = Task::factory().completed().create().await?;
    for _ in 0..2 {
        phone
            .reopen(&done, &key(14), 1)
            .await?
            .assert_ok()
            .assert_json_path("revision", 2);
    }

    assert_eq!(TaskCompletion::query().count().await?, 1);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::subject_id.eq(task.id))
            .count()
            .await?,
        3,
    );

    // The first send of a later edit moved the task on: a repeat of an older one shows it as it is now.
    phone
        .edit(&task, &key(11), json!({ "revision": 1, "title": "Once" }))
        .await?
        .assert_ok()
        .assert_json_path("revision", 4);

    Ok(())
}

#[laravel::test]
async fn mobile_b20_a_repeat_succeeds_though_its_input_is_no_longer_allowed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().assignable().create().await?;
    let task = Task::factory().create().await?;
    let phone = Phone::of(&app, &user).await?;
    let edit = json!({ "revision": 1, "owner_id": owner.id });

    phone.edit(&task, FIRST, edit.clone()).await?.assert_ok();
    Person::query()
        .filter(Person::id.eq(owner.id))
        .update()
        .is_assignable(false)
        .await?;

    phone
        .edit(&task, FIRST, edit)
        .await?
        .assert_ok()
        .assert_json_path("revision", 2);

    Ok(())
}

#[laravel::test]
async fn mobile_b20_a_key_belongs_to_one_member_and_one_edit(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let phone = Phone::of(&app, &user).await?;

    app.patch(route!(api_tasks::update, &task)?)
        .token(&phone.token)
        .json(json!({ "revision": 1, "title": "No key" }))
        .await
        .assert_unprocessable()
        .assert_json_path("errors.idempotency_key", ["required"]);

    phone
        .edit(&task, FIRST, json!({ "revision": 1, "title": "First" }))
        .await?
        .assert_ok();
    phone
        .edit(&task, FIRST, json!({ "revision": 2, "title": "Another" }))
        .await?
        .assert_unprocessable()
        .assert_json_path("errors.idempotency_key", ["reused"]);
    assert_eq!(reloaded(&task).await?.title, "First");

    Phone::of(&app, &other)
        .await?
        .edit(&task, FIRST, json!({ "revision": 2, "title": "Theirs" }))
        .await?
        .assert_ok()
        .assert_json_path("title", "Theirs");

    Ok(())
}

#[laravel::test]
async fn mobile_b20_a_refused_edit_can_be_corrected_with_its_key(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory() { user_id: member.id }).await?;
    let given = Task::factory().owned_by(&person).create().await?;
    let own = create!(Task::factory() { created_by: member.id }).await?;
    let hidden = Committee::factory().create().await?;
    let phone = Phone::of(&app, &member).await?;

    phone
        .edit(&given, FIRST, json!({ "revision": 1, "title": "Not mine to change" }))
        .await?
        .assert_forbidden();
    phone
        .edit(&own, FIRST, json!({ "revision": 1, "title": "" }))
        .await?
        .assert_invalid(&["title"]);
    phone
        .edit(&own, FIRST, json!({ "revision": 1, "committee_id": hidden.id }))
        .await?
        .assert_not_found();
    assert_eq!(IdempotencyKey::query().count().await?, 0);

    phone
        .edit(&own, FIRST, json!({ "revision": 1, "title": "Corrected" }))
        .await?
        .assert_ok()
        .assert_json_path("title", "Corrected");

    Ok(())
}

#[laravel::test]
async fn mobile_b20_keys_are_kept_for_90_days(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    Phone::of(&app, &user)
        .await?
        .edit(&task, FIRST, json!({ "revision": 1, "title": "Once" }))
        .await?
        .assert_ok();

    app.travel((89 * 24).hours());
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(IdempotencyKey::query().count().await?, 1);

    app.travel((2 * 24).hours());
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(IdempotencyKey::query().count().await?, 0);

    Ok(())
}
