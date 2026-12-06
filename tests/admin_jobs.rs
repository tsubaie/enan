use app::http::handlers::{admin_overview, audit_entries, job_retries, jobs, sessions};
use app::models::{AuditEntry, FailedJob, QueuedJob, User};
use laravel::model::create;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::json;

const PAYLOAD: &str = r#"{"version":1,"id":"j","job":"app::jobs::SendLoginCode","data":{}}"#;

async fn waiting(reserved: bool) -> laravel::Result<QueuedJob> {
    create!(QueuedJob {
        queue: "default",
        payload: PAYLOAD,
        attempts: 0,
        reserved_at: reserved.then(laravel::now),
        available_at: laravel::now(),
    })
    .await
}

async fn failed(job_id: &str) -> laravel::Result<FailedJob> {
    create!(FailedJob {
        job_id: job_id,
        connection: "database",
        queue: "default",
        payload: PAYLOAD,
        error: "mail was not sent: network\n  at somewhere",
        failed_at: laravel::now(),
    })
    .await
}

#[laravel::test]
async fn admin_b15_jobs_and_the_audit_log_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let job = waiting(false).await?;

    for page in [
        route!(jobs::index)?,
        route!(audit_entries::index)?,
        route!(admin_overview::show)?,
    ] {
        app.get(&page).await.assert_redirect_to(route!(sessions::create)?);
        app.get(&page).acting_as(&member).await.assert_status(403);
    }
    app.delete(route!(jobs::destroy, job.id)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(job_retries::store, "any")?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    assert_eq!(QueuedJob::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn admin_b15_the_page_lists_what_waits_runs_and_failed(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    waiting(false).await?;
    waiting(true).await?;
    failed("job-1").await?;

    app.get(route!(jobs::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Jobs")
        .has_count("jobs", 3)
        .equals("jobs.0.state", "running")
        .equals("jobs.1.state", "queued")
        .equals("jobs.1.kind", "SendLoginCode")
        .equals("jobs.2.state", "failed")
        .equals("jobs.2.id", "job-1")
        // Only the first line of an error is shown, never the trace.
        .equals("jobs.2.error", "mail was not sent: network");

    Ok(())
}

#[laravel::test]
async fn admin_b15_cancel_takes_a_waiting_job_off_the_queue_but_not_a_running_one(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let queued = waiting(false).await?;
    let running = waiting(true).await?;

    app.delete(route!(jobs::destroy, queued.id)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    app.delete(route!(jobs::destroy, running.id)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_not_found();

    assert_eq!(QueuedJob::query().count().await?, 1);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("job.cancelled"))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn admin_b15_retry_hands_a_failed_job_to_the_queues_own_retry(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let processes = process::fake();

    failed("job-9").await?;

    app.post(route!(job_retries::store, "unknown")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_not_found();
    processes.assert_nothing_ran();

    app.post(route!(job_retries::store, "job-9")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    processes.assert_ran_where(|run| run.command().ends_with("queue:retry job-9"));

    Ok(())
}

#[laravel::test]
async fn admin_b16_the_audit_log_is_narrowed_by_kind_change_and_day(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let record = |action: &'static str| app::actions::audit::record_change(Some(&admin), action, admin.id, json!({}));

    app.travel_to("2026-12-01T10:00:00Z".parse::<laravel::time::Timestamp>()?);
    record("task.deleted").await?;
    app.travel_to("2026-12-03T10:00:00Z".parse::<laravel::time::Timestamp>()?);
    record("task.restored").await?;
    record("user.created").await?;
    record("session.signed_in").await?;
    // An action names what changed before the word for what was done.
    record("task.title_changed").await?;
    record("kpi.reading_removed").await?;
    record("kpi.reading_added").await?;

    let list = async |query: &str, count: usize| -> laravel::Result<()> {
        app.get(format!("{}?{query}", route!(audit_entries::index)?))
            .acting_as(&admin)
            .await
            .assert_inertia()
            .component("admin/Audit")
            .has_count("entries", count);

        Ok(())
    };

    // ADMIN-B72: sign-ins are shown only when asked for.
    list("", 6).await?;
    list("kind=sign_in", 1).await?;
    list("kind=tasks", 3).await?;
    list("kind=tasks&change=removed", 1).await?;
    list("kind=tasks&change=changed", 2).await?;
    list("change=removed", 2).await?;
    list("change=added", 2).await?;
    // ADMIN-B73: both days are included.
    list("from=2026-12-03&to=2026-12-03", 5).await?;
    list("to=2026-12-01", 1).await?;
    list("from=2026-12-04", 0).await?;

    app.get(route!(audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        // The newest is first, so the oldest is last.
        .equals("entries.5.action", "task.deleted")
        .equals("entries.5.actor", admin.name.as_str());

    Ok(())
}

#[laravel::test]
async fn admin_b73_a_day_is_counted_in_the_workspaces_time_zone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app::actions::settings::update(&admin, "workspace.timezone", &json!("Asia/Riyadh"))
        .await?
        .expect("saved");
    // Half past one in the morning of 3 December in Riyadh, still 2 December in UTC.
    app.travel_to("2026-12-02T22:30:00Z".parse::<laravel::time::Timestamp>()?);
    app::actions::audit::record_change(Some(&admin), "task.deleted", admin.id, json!({})).await?;

    for (query, count) in [("kind=tasks&from=2026-12-03", 1), ("kind=tasks&to=2026-12-02", 0)] {
        app.get(format!("{}?{query}", route!(audit_entries::index)?))
            .acting_as(&admin)
            .await
            .assert_inertia()
            .has_count("entries", count);
    }

    Ok(())
}

#[laravel::test]
async fn admin_b16_entries_older_than_the_first_hundred_are_reached_by_asking_for_more(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for _ in 0..101 {
        app::actions::audit::record_change(Some(&admin), "task.deleted", admin.id, json!({})).await?;
    }

    app.get(route!(audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("entries", 100)
        .equals("more", true);
    app.get(format!("{}?limit=200", route!(audit_entries::index)?))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("entries", 101)
        .equals("more", false);

    Ok(())
}

#[laravel::test]
async fn admin_b39_the_overview_says_what_needs_the_administrator(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    User::factory().inactive().create().await?;
    failed("job-2").await?;

    app.get(route!(admin_overview::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Overview")
        .equals("members.active", 1)
        .equals("members.admins", 1)
        .equals("active_jobs", 0)
        .equals("failed_jobs", 1);

    Ok(())
}

#[laravel::test]
async fn admin_b15_completed_job_history_includes_duration_actor_and_meta(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app::actions::audit::record_change(
        Some(&admin),
        "backup.created",
        AuditEntry::WORKSPACE,
        json!({ "id": "b-1", "bytes": 77_516, "duration_ms": 142, "trigger": "manual" }),
    )
    .await?;

    app.get(route!(jobs::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Jobs")
        .has_count("jobs", 1)
        .equals("jobs.0.kind", "CreateBackup")
        .equals("jobs.0.state", "completed")
        .equals("jobs.0.duration_ms", 142)
        .equals("jobs.0.actor", admin.name.as_str())
        .equals("jobs.0.meta.bytes", 77_516);

    Ok(())
}
