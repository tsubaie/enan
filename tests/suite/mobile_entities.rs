use app::actions::committees;
use app::actions::mobile::SCOPE;
use app::actions::notifications::emit_to_users;
use app::models::{
    AuditEntry, Committee, CommitteeDecision, DecisionStatus, IdempotencyKey, Kpi, Note, NotificationKind,
    NotificationSubject, Person, Task, TaskPriority, User,
};
use app::support::tasks::today;
use laravel::auth::PersonalAccessToken;
use laravel::http::Method;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

const FIRST: &str = "0195c1f0-0000-7000-8000-000000000001";
const SECOND: &str = "0195c1f0-0000-7000-8000-000000000002";
const THIRD: &str = "0195c1f0-0000-7000-8000-000000000003";
const OP: &str = "0195c1f0-0000-7000-8000-000000000004";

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
        self.app
            .get(format!("/api/v1{}", path.as_ref()))
            .token(&self.token)
            .await
    }

    async fn read(&self, path: impl AsRef<str>) -> Value {
        let response = self.get(path).await;
        response.assert_ok();

        response.json()
    }

    async fn send(&self, method: Method, path: impl AsRef<str>, key: &str, body: Value) -> TestResponse {
        let path = format!("/api/v1{}", path.as_ref());
        let request = match method {
            Method::POST => self.app.post(path),
            Method::PATCH => self.app.patch(path),
            _ => self.app.delete(path),
        };

        request
            .token(&self.token)
            .header("idempotency-key", key)
            .json(body)
            .await
    }
}

fn ids(page: &Value) -> Vec<&str> {
    page["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str())
        .collect()
}

async fn decided(committee: &Committee, code: &str) -> laravel::Result<CommitteeDecision> {
    create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: code.to_owned(),
        title: "Appoint an auditor",
        decision_date: today()?,
    })
    .await
}

async fn tell(user: &User, subject: (NotificationSubject, Uuid)) -> laravel::Result<()> {
    let kind = match subject.0 {
        NotificationSubject::Note => NotificationKind::NoteMentioned,
        _ => NotificationKind::TaskAssigned,
    };

    emit_to_users(None, kind, subject, &[user.id]).await
}

#[laravel::test]
async fn mobile_b23_notes_are_listed_and_read(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let person = Person::factory().named("Noura").create().await?;
    let note = Note::factory()
        .titled("Budget meeting")
        .tagged(&["money"])
        .create()
        .await?;
    Note::factory().titled("Something else").create().await?;
    let late = today()?.saturating_sub(40.days());
    Task::factory()
        .from_note(&note)
        .due(late)
        .owned_by(&person)
        .create()
        .await?;
    let phone = Phone::of(&app, &user).await?;

    let list = phone.read("/notes?q=budget&tag=money").await;
    assert_eq!(ids(&list["notes"]), [note.id.to_string()]);
    assert_eq!(list["view"], "all");
    assert_eq!(list["counts"]["all"], 1);
    assert_eq!(list["notes"]["data"][0]["open_tasks"], 1);

    let record = phone.read(format!("/notes/{}", note.id)).await;
    assert_eq!(record["title"], "Budget meeting");
    assert_eq!(record["tasks"][0]["due_date"], late.to_string());
    assert_eq!(record["tasks"][0]["band"], "overdue");
    assert_eq!(record["tasks"][0]["owner"]["id"], person.id.to_string());

    Ok(())
}

#[laravel::test]
async fn mobile_b24_kpis_are_listed_and_read(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let kpi = Kpi::factory().named("Revenue").create().await?;
    Kpi::factory().named("Visits").create().await?;
    let phone = Phone::of(&app, &user).await?;

    let list = phone.read("/kpis?view=no_data&q=revenue").await;
    assert_eq!(ids(&list["kpis"]), [kpi.id.to_string()]);
    assert_eq!(list["view"], "no_data");
    assert_eq!(list["counts"]["all"], 1);

    let record = phone.read(format!("/kpis/{}", kpi.id)).await;
    assert_eq!(record["name"], "Revenue");
    assert_eq!(record["readings"], json!([]));

    Ok(())
}

#[laravel::test]
async fn mobile_b25_committees_are_listed_and_read(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    Committee::factory().named("Planning").external().create().await?;
    let decision = decided(&committee, "RES-1").await?;
    let task = Task::factory().of_committee(&committee).create().await?;
    let note = Note::factory().of_committee(&committee).create().await?;
    let phone = Phone::of(&app, &user).await?;

    let list = phone.read("/committees?scope=internal").await;
    assert_eq!(ids(&list["committees"]), [committee.id.to_string()]);
    assert_eq!(list["committees"]["data"][0]["stats"]["open"], 1);

    let record = phone.read(format!("/committees/{}", committee.id)).await;
    assert_eq!(record["decisions"][0]["id"], decision.id.to_string());
    assert_eq!(record["tasks"][0]["id"], task.id.to_string());
    assert_eq!(record["notes"][0]["id"], note.id.to_string());

    Ok(())
}

#[laravel::test]
async fn mobile_b26_a_decision_is_read_by_its_own_id_and_its_status_changes(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let decision = decided(&committee, "RES-1").await?;
    let path = format!("/decisions/{}", decision.id);
    let phone = Phone::of(&app, &user).await?;

    let record = phone.read(&path).await;
    assert_eq!(record["reference_code"], "RES-1");
    assert_eq!(record["committee"]["name"], "Audit");
    assert_eq!(record["can_edit"], true);

    let edit = json!({ "revision": 1, "status": "implemented" });
    for _ in 0..2 {
        let changed = phone.send(Method::PATCH, &path, FIRST, edit.clone()).await;
        changed.assert_ok();
        assert_eq!(changed.json()["status"], "implemented");
        assert_eq!(changed.json()["revision"], 2);
        assert_eq!(changed.json()["title"], "Appoint an auditor");
    }
    let audited = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(committee.id))
        .count()
        .await?;
    assert_eq!(audited, 1);

    let stale = phone
        .send(
            Method::PATCH,
            &path,
            SECOND,
            json!({ "revision": 1, "status": "deferred" }),
        )
        .await;
    stale.assert_unprocessable();
    assert_eq!(stale.json()["errors"]["revision"], json!(["conflict"]));

    committees::remove_decision(&user, &committee, &decision).await?;
    phone.get(&path).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn mobile_b26_a_member_who_only_reads_a_committee_does_not_change_its_decisions(
    app: Application,
) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let committee = Committee::factory().create().await?;
    create!(Task::factory().of_committee(&committee) { created_by: member.id }).await?;
    let hidden = Note::factory().of_committee(&committee).create().await?;
    let decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "RES-1",
        title: "Appoint an auditor",
        decision_date: today()?,
        source_note_id: hidden.id,
    })
    .await?;
    let path = format!("/decisions/{}", decision.id);
    let phone = Phone::of(&app, &member).await?;

    let record = phone.read(&path).await;
    assert_eq!(record["can_edit"], false);
    assert_eq!(record["source_note"], Value::Null);

    phone
        .send(
            Method::PATCH,
            &path,
            FIRST,
            json!({ "revision": 1, "status": "implemented" }),
        )
        .await
        .assert_forbidden();
    let kept = CommitteeDecision::find_or_fail(decision.id).await?;
    assert_eq!(kept.status, DecisionStatus::PendingImplementation);

    Ok(())
}

#[laravel::test]
async fn mobile_b27_people_are_listed_and_read_with_their_tasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let person = Person::factory().named("Noura").internal().create().await?;
    Person::factory().named("Huda").create().await?;
    let task = Task::factory()
        .owned_by(&person)
        .priority(TaskPriority::High)
        .create()
        .await?;
    Task::factory().subtask_of(&task).completed().create().await?;
    Task::factory().subtask_of(&task).create().await?;
    let phone = Phone::of(&app, &user).await?;

    let list = phone.read("/people?view=internal").await;
    assert_eq!(ids(&list["people"]), [person.id.to_string()]);
    assert_eq!(list["counts"]["external"], 1);

    let record = phone.read(format!("/people/{}", person.id)).await;
    let assigned = &record["tasks"][0];
    assert_eq!(assigned["id"], task.id.to_string());
    assert_eq!(assigned["revision"], 1);
    assert_eq!(assigned["status"], "inbox");
    assert_eq!(assigned["priority"], "high");
    assert_eq!(assigned["subtasks"], json!({ "done": 1, "total": 2 }));

    Ok(())
}

#[laravel::test]
async fn mobile_b28_the_feed_names_the_record_of_each_line(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let other = User::factory().create().await?;
    let task = Task::factory().titled("Call the bank").create().await?;
    let note = Note::factory().create().await?;
    tell(&user, (NotificationSubject::Task, task.id)).await?;
    tell(&user, (NotificationSubject::Note, note.id)).await?;
    tell(&other, (NotificationSubject::Task, task.id)).await?;
    let phone = Phone::of(&app, &user).await?;

    let feed = phone.read("/notifications?kind=tasks&unread=true").await;
    assert_eq!(feed["unread"], 2);
    assert_eq!(feed["total"], 1);
    assert_eq!(feed["items"][0]["title"], "Call the bank");
    assert_eq!(feed["items"][0]["subject_type"], "task");
    assert_eq!(feed["items"][0]["subject_id"], task.id.to_string());

    Ok(())
}

#[laravel::test]
async fn mobile_b29_reading_answers_with_what_is_left(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let other = User::factory().admin().create().await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    tell(&user, (NotificationSubject::Task, task.id)).await?;
    tell(&user, (NotificationSubject::Note, note.id)).await?;
    let phone = Phone::of(&app, &user).await?;
    let feed = phone.read("/notifications?kind=tasks").await;
    let line = format!(
        "/notifications/{}/read",
        feed["items"][0]["id"].as_str().unwrap_or_default()
    );

    Phone::of(&app, &other)
        .await?
        .send(Method::POST, &line, FIRST, json!({}))
        .await
        .assert_not_found();
    let read = phone.send(Method::POST, &line, FIRST, json!({})).await;
    read.assert_ok();
    assert_eq!(read.json(), json!({ "unread": 1 }));

    let all = phone
        .send(Method::POST, "/notifications/read-all", SECOND, json!({}))
        .await;
    all.assert_ok();
    assert_eq!(all.json(), json!({ "unread": 0 }));

    tell(&user, (NotificationSubject::Task, task.id)).await?;
    let again = phone
        .send(Method::POST, "/notifications/read-all", SECOND, json!({}))
        .await;
    assert_eq!(again.json(), json!({ "unread": 1 }), "what came later stays unread");

    Ok(())
}

#[laravel::test]
async fn mobile_b30_a_hidden_record_is_as_a_missing_one(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let committee = Committee::factory().create().await?;
    let decision = decided(&committee, "RES-1").await?;
    let person = Person::factory().create().await?;
    Task::factory().owned_by(&person).create().await?;
    tell(&member, (NotificationSubject::Task, task.id)).await?;
    let phone = Phone::of(&app, &member).await?;

    for (list, record) in [
        ("tasks", task.id),
        ("notes", note.id),
        ("kpis", kpi.id),
        ("committees", committee.id),
    ] {
        let listed = phone.read(format!("/{list}?view=all")).await;
        assert_eq!(listed[list]["total"], 0, "{list}");
        assert_eq!(listed["counts"]["all"], 0, "{list}");

        for id in [record.to_string(), OP.to_owned()] {
            phone.get(format!("/{list}/{id}")).await.assert_not_found();
        }
    }
    assert_eq!(phone.read("/notifications").await["items"], json!([]));

    // ACCESS-B08: the directory is open to every member, and what a person has to do is not.
    let known = phone.read(format!("/people/{}", person.id)).await;
    assert_eq!(known["open_tasks"], 0);
    assert_eq!(known["tasks"], json!([]));

    let trash = json!({ "revision": 1, "op": OP });
    let status = json!({ "revision": 1, "status": "implemented" });
    for (method, path, body) in [
        (Method::PATCH, "/tasks/{}", json!({ "revision": 1, "title": "Mine" })),
        (Method::DELETE, "/tasks/{}", trash.clone()),
        (Method::POST, "/tasks/{}/completion", trash.clone()),
        (Method::DELETE, "/tasks/{}/completion", trash.clone()),
        (Method::POST, "/tasks/{}/reopening", json!({ "revision": 1 })),
        (Method::POST, "/tasks/{}/restoration", trash),
        (Method::POST, "/tasks/{}/promotion", json!({ "revision": 1 })),
        (Method::PATCH, "/decisions/{}", status),
    ] {
        let hidden = if path.starts_with("/tasks") {
            task.id
        } else {
            decision.id
        };
        for id in [hidden.to_string(), OP.to_owned()] {
            // Nor does a request that would be refused anyway tell them apart.
            for (key, body) in [(FIRST, body.clone()), ("", body.clone()), (FIRST, json!({}))] {
                phone
                    .send(method.clone(), path.replace("{}", &id), key, body)
                    .await
                    .assert_not_found();
            }
        }
    }
    phone
        .get(format!("/decisions/{}", decision.id))
        .await
        .assert_not_found();
    for field in [
        json!({ "title": "Mine", "parent_id": task.id }),
        json!({ "title": "Mine", "committee_id": committee.id }),
        json!({ "title": "Mine", "source_note_id": note.id }),
        json!({ "title": "Mine", "parent_id": OP }),
    ] {
        phone
            .send(Method::POST, "/tasks", FIRST, field)
            .await
            .assert_not_found();
    }

    let kept = Task::find_or_fail(task.id).await?;
    assert_eq!((kept.revision, kept.deleted_at), (1, None));
    assert_eq!(CommitteeDecision::find_or_fail(decision.id).await?.revision, 1);
    assert_eq!(IdempotencyKey::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn mobile_b31_a_task_made_twice_by_one_request_is_one_task(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let phone = Phone::of(&app, &member).await?;
    let task = json!({ "title": "Call the bank", "priority": "high", "due_date": "2026-12-08" });

    let refused = phone.send(Method::POST, "/tasks", FIRST, json!({ "title": "" })).await;
    refused.assert_unprocessable();
    assert!(refused.json()["errors"]["title"].is_array());

    let made = phone.send(Method::POST, "/tasks", FIRST, task.clone()).await;
    made.assert_ok();
    assert_eq!(made.json()["title"], "Call the bank");
    assert_eq!(made.json()["due_date"], "2026-12-08");
    assert_eq!(made.json()["revision"], 1);
    let again = phone.send(Method::POST, "/tasks", FIRST, task).await;
    again.assert_ok();
    assert_eq!(again.json()["id"], made.json()["id"]);
    assert_eq!(Task::query().count().await?, 1);

    let other = phone
        .send(Method::POST, "/tasks", FIRST, json!({ "title": "Another" }))
        .await;
    other.assert_unprocessable();
    assert_eq!(other.json()["errors"]["idempotency_key"], json!(["reused"]));

    let parent = made.json()["id"].clone();
    let step = phone
        .send(
            Method::POST,
            "/tasks",
            SECOND,
            json!({ "title": "Find the number", "parent_id": parent }),
        )
        .await;
    step.assert_ok();
    let record = phone
        .read(format!("/tasks/{}", parent.as_str().unwrap_or_default()))
        .await;
    assert_eq!(record["subtasks"][0]["id"], step.json()["id"]);

    let deeper = phone
        .send(
            Method::POST,
            "/tasks",
            THIRD,
            json!({ "title": "Too deep", "parent_id": step.json()["id"] }),
        )
        .await;
    deeper.assert_unprocessable();
    assert_eq!(deeper.json()["errors"]["parent_id"], json!(["rule_violation"]));

    Ok(())
}

#[laravel::test]
async fn mobile_b32_a_task_goes_to_the_trash_and_comes_back(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let task = create!(Task::factory() { created_by: member.id }).await?;
    let step = Task::factory().subtask_of(&task).create().await?;
    let path = format!("/tasks/{}", task.id);
    let phone = Phone::of(&app, &member).await?;

    let stale = phone
        .send(Method::DELETE, &path, FIRST, json!({ "revision": 9, "op": OP }))
        .await;
    stale.assert_unprocessable();
    assert_eq!(stale.json()["errors"]["revision"], json!(["conflict"]));

    for _ in 0..2 {
        let deleted = phone
            .send(Method::DELETE, &path, FIRST, json!({ "revision": 1, "op": OP }))
            .await;
        deleted.assert_ok();
        assert_eq!(deleted.json()["revision"], 2);
        assert_eq!(deleted.json()["deleted_op_id"], OP);
    }
    assert!(Task::find_or_fail(step.id).await?.deleted_at.is_some());

    let restoration = format!("{path}/restoration");
    for _ in 0..2 {
        let restored = phone
            .send(Method::POST, &restoration, SECOND, json!({ "revision": 2, "op": OP }))
            .await;
        restored.assert_ok();
        assert_eq!(restored.json()["revision"], 3);
        assert_eq!(restored.json()["deleted_at"], Value::Null);
        assert_eq!(restored.json()["subtasks"][0]["id"], step.id.to_string());
    }

    Ok(())
}

#[laravel::test]
async fn mobile_b32_only_the_creator_deletes_a_task_they_share(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory() { user_id: member.id }).await?;
    let task = Task::factory().owned_by(&person).create().await?;
    let phone = Phone::of(&app, &member).await?;

    phone
        .send(
            Method::DELETE,
            format!("/tasks/{}", task.id),
            FIRST,
            json!({ "revision": 1, "op": OP }),
        )
        .await
        .assert_forbidden();
    assert!(Task::find_or_fail(task.id).await?.deleted_at.is_none());

    Ok(())
}

#[laravel::test]
async fn mobile_b33_a_subtask_becomes_a_task(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let task = Task::factory().create().await?;
    let step = Task::factory().subtask_of(&task).create().await?;
    let path = format!("/tasks/{}/promotion", step.id);
    let phone = Phone::of(&app, &user).await?;

    for _ in 0..2 {
        let promoted = phone.send(Method::POST, &path, FIRST, json!({ "revision": 1 })).await;
        promoted.assert_ok();
        assert_eq!(promoted.json()["id"], step.id.to_string());
        assert_eq!(promoted.json()["revision"], 2);
    }
    assert_eq!(Task::find_or_fail(step.id).await?.parent_id, None);

    Ok(())
}
