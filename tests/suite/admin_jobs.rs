use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::config::mail::WORKSPACE_MAILER;
use app::http::handlers::{admin_overview, audit_entries, job_retries, jobs, sessions};
use app::jobs::{PurgeTrash, SendLoginCode};
use app::models::{AuditEntry, FailedJob, User};
use app::support::locale::Locale;
use laravel::mail::{Email, SentMessage, Transport};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

const PAYLOAD: &str = r#"{"version":1,"id":"j","job":"app::jobs::SendLoginCode","data":{}}"#;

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

    for page in [
        route!(jobs::index)?,
        route!(audit_entries::index)?,
        route!(admin_overview::show)?,
    ] {
        app.get(&page).await.assert_redirect_to(route!(sessions::create)?);
        app.get(&page).acting_as(&member).await.assert_status(403);
    }
    app.post(route!(job_retries::store, "any")?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    Ok(())
}

fn app_on_the_database_queue() -> Application {
    app::testing::configure()
        .with_env("QUEUE_CONNECTION", "database")
        .create()
}

#[laravel::test(app = app_on_the_database_queue)]
async fn admin_b15_the_page_counts_the_queue_and_lists_what_failed(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Any job but a unique one, whose second dispatch would be dropped (CreateBackup is).
    PurgeTrash.dispatch().await?;
    PurgeTrash.dispatch().delay(10.minutes()).await?;
    failed("job-1").await?;

    app.get(route!(jobs::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Jobs")
        .equals("queue.pending", 1)
        .equals("queue.delayed", 1)
        .equals("queue.running", 0)
        .has_count("jobs", 1)
        .equals("jobs.0.state", "failed")
        .equals("jobs.0.id", "job-1")
        // Only the first line of an error is shown, never the trace.
        .equals("jobs.0.error", "mail was not sent: network");
    app.get(route!(admin_overview::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("active_jobs", 2);

    Ok(())
}

#[laravel::test(app = app_on_the_database_queue)]
async fn admin_b15_retry_hands_a_failed_job_to_the_queues_own_retry(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let missing_id = laravel::str::uuid7().to_string();

    // Dispatch a real job on a named queue so the stored payload matches the framework's exact format.
    let job_id = PurgeTrash
        .dispatch()
        .on_queue("notifications")
        .await?
        .expect("job dispatched")
        .to_string();
    let payload: String = laravel::db::query!("SELECT payload FROM jobs LIMIT 1")
        .scalar()
        .await?
        .expect("queued payload");
    laravel::db::query!("DELETE FROM jobs").delete().await?;

    create!(FailedJob {
        job_id: job_id.as_str(),
        connection: "database",
        queue: "notifications",
        payload: payload.as_str(),
        error: "transient failure",
        failed_at: laravel::now(),
    })
    .await?;

    // Malformed IDs and unknown valid UUIDs return 404 without auditing.
    for unknown in ["unknown", "job-9", missing_id.as_str()] {
        app.post(route!(job_retries::store, unknown)?)
            .from("/")
            .acting_as(&admin)
            .await
            .assert_not_found();
    }
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("job.retried"))
            .count()
            .await?,
        0
    );

    // Retrying a valid failed job requeues it on its original queue with the same payload and audits once.
    app.post(route!(job_retries::store, job_id.as_str())?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(FailedJob::query().count().await?, 0);
    let queued = laravel::db::query!("SELECT queue, payload FROM jobs").select().await?;
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].try_get::<String>("queue")?, "notifications");
    let requeued_payload: serde_json::Value = serde_json::from_str(&queued[0].try_get::<String>("payload")?)?;
    assert_eq!(requeued_payload["id"], job_id);
    assert_eq!(requeued_payload["job"], "app::jobs::purge_trash::PurgeTrash");
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("job.retried"))
            .count()
            .await?,
        1
    );

    // A second retry request for the same failure returns 404 and does not re-audit.
    app.post(route!(job_retries::store, job_id.as_str())?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_not_found();
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("job.retried"))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test(app = app_on_the_database_queue)]
async fn admin_b15_retry_distinguishes_queue_outage_from_missing_job(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let job_id = PurgeTrash.dispatch().await?.expect("job dispatched").to_string();
    let payload: String = laravel::db::query!("SELECT payload FROM jobs LIMIT 1")
        .scalar()
        .await?
        .expect("queued payload");
    laravel::db::query!("DELETE FROM jobs").delete().await?;

    create!(FailedJob {
        job_id: job_id.as_str(),
        connection: "unavailable",
        queue: "default",
        payload: payload.as_str(),
        error: "queue down",
        failed_at: laravel::now(),
    })
    .await?;

    app.post(route!(job_retries::store, job_id.as_str())?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_status(500);

    // Failed job stays intact and no audit entry is written.
    assert_eq!(FailedJob::query().count().await?, 1);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("job.retried"))
            .count()
            .await?,
        0
    );

    Ok(())
}

struct FailOnceTransport {
    attempts: Arc<AtomicUsize>,
    delivered: Arc<Mutex<Vec<String>>>,
}

impl Transport for FailOnceTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        if self.attempts.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(std::io::Error::other("simulated transient SMTP outage").into());
        }

        self.delivered
            .lock()
            .unwrap()
            .push(email.text().unwrap_or_default().to_owned());
        Ok(SentMessage::new(email.id()))
    }
}

#[laravel::test]
async fn admin_b15_worker_fails_once_retries_via_admin_route_and_succeeds() -> laravel::Result<()> {
    let attempts = Arc::new(AtomicUsize::new(0));
    let delivered = Arc::new(Mutex::new(Vec::<String>::new()));
    let transport_attempts = Arc::clone(&attempts);
    let transport_delivered = Arc::clone(&delivered);

    let app = app::testing::configure()
        .with_envs([
            ("QUEUE_CONNECTION", "database"),
            ("MAIL_MAILER", WORKSPACE_MAILER),
            ("MAIL_TRIES", "1"),
        ])
        .with_services(move |app| {
            let attempts = Arc::clone(&transport_attempts);
            let delivered = Arc::clone(&transport_delivered);
            app.mail().extend(WORKSPACE_MAILER, move |_, _| {
                let attempts = Arc::clone(&attempts);
                let delivered = Arc::clone(&delivered);
                async move { Ok(FailOnceTransport { attempts, delivered }) }
            });
        })
        .create();

    app.scope(async || -> laravel::Result<()> {
        let admin = User::factory().admin().create().await?;
        let member = User::factory().create().await?;

        SendLoginCode {
            email: member.email.clone(),
            locale: Locale::En,
        }
        .dispatch()
        .await?;

        // Worker runs SendLoginCode (which queues LoginCode) and attempts delivery, failing once into failed_jobs.
        app.command("queue:work --stop-when-empty").await.assert_successful();

        let failed_jobs = FailedJob::query().get().await?;
        assert_eq!(failed_jobs.len(), 1);
        let failed_id = failed_jobs[0].job_id.clone();

        // Admin retries the failed delivery through the HTTP route.
        app.post(route!(job_retries::store, failed_id.as_str())?)
            .from("/")
            .acting_as(&admin)
            .await
            .assert_redirect_back_without_errors();

        // Cannot be retried again from the old failed record.
        app.post(route!(job_retries::store, failed_id.as_str())?)
            .from("/")
            .acting_as(&admin)
            .await
            .assert_not_found();

        // Next worker pass delivers the retried mailable cleanly without regenerating a new code.
        app.command("queue:work --stop-when-empty").await.assert_successful();

        assert_eq!(FailedJob::query().count().await?, 0);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        let bodies = delivered.lock().unwrap();
        assert_eq!(bodies.len(), 1);
        assert!(bodies[0].contains("sign-in code") || bodies[0].chars().any(|c| c.is_ascii_digit()));

        Ok(())
    })
    .await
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
