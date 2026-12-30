use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::tasks::{Grouping, NewTask, Write, create, group, reorder};
use app::http::handlers::{
    task_completions, task_groups, task_promotions, task_reopenings, task_subtask_orders, tasks,
};
use app::models::{AuditEntry, Task, TaskStatus, User};
use laravel::db;
use laravel::str::Uuid;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000213";

async fn made_by(subject: Uuid, action: &str) -> laravel::Result<Vec<Option<Uuid>>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(subject) & AuditEntry::action.eq(action))
        .get()
        .await?;

    Ok(entries.into_iter().map(|entry| entry.actor_id).collect())
}

#[laravel::test]
async fn admin_b36_every_change_to_a_task_names_the_signed_in_member(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let parent = Task::factory().create().await?;
    let a = Task::factory().subtask_of(&parent).create().await?;
    let b = Task::factory().subtask_of(&parent).create().await?;

    // `actor_id` in the body is somebody else's, and is not believed.
    let at = |revision: i64| json!({"revision": revision, "op": OP, "actor_id": other.id});

    app.post(route!(task_completions::store, &task)?)
        .acting_as(&user)
        .json(at(1))
        .await
        .assert_redirect();
    app.delete(route!(task_completions::destroy, &task)?)
        .acting_as(&user)
        .json(at(2))
        .await
        .assert_redirect();
    let now = Task::find_or_fail(task.id).await?.revision;
    app.post(route!(task_completions::store, &task)?)
        .acting_as(&user)
        .json(json!({"revision": now, "op": laravel::str::uuid7(), "actor_id": other.id}))
        .await
        .assert_redirect();
    app.post(route!(task_reopenings::store, &task)?)
        .acting_as(&user)
        .json(at(now + 1))
        .await
        .assert_redirect();
    app.put(route!(task_subtask_orders::update, &parent)?)
        .acting_as(&user)
        .json(json!({"ids": [b.id, a.id], "actor_id": other.id}))
        .await
        .assert_redirect();
    app.post(route!(task_promotions::store, &a)?)
        .acting_as(&user)
        .json(at(1))
        .await
        .assert_redirect();
    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .json(json!({"title": "Board", "ids": [a.id, task.id], "actor_id": other.id}))
        .await
        .assert_redirect();
    let group = Task::query().filter(Task::title.eq("Board")).first_or_fail().await?;

    for (subject, action, times) in [
        (task.id, "task.completed", 2),
        (task.id, "task.completion_undone", 1),
        (task.id, "task.reopened", 1),
        (parent.id, "task.subtasks_reordered", 1),
        (a.id, "task.promoted", 1),
        (group.id, "task.grouped", 1),
    ] {
        assert_eq!(made_by(subject, action).await?, vec![Some(user.id); times], "{action}");
    }

    Ok(())
}

#[laravel::test]
async fn admin_b36_a_change_whose_entry_cannot_be_written_is_not_made(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().titled("Before").create().await?;

    db::query!("ALTER TABLE audit_log ADD CONSTRAINT refused CHECK (action <> 'task.title_changed')")
        .statement()
        .await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "title": "After"}))
        .await
        .assert_status(500);

    let kept = Task::find_or_fail(task.id).await?;
    assert_eq!((kept.title.as_str(), kept.revision), ("Before", 1));
    assert_eq!(AuditEntry::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn tasks_i05_two_subtasks_added_at_once_take_different_places(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = |title: &str| NewTask {
        title: title.to_owned(),
        description: None,
        status: TaskStatus::default(),
        priority: None,
        due_date: None,
        parent_id: Some(parent.id),
        owner_id: None,
        committee_id: None,
        source_note_id: None,
    };

    let (one, two) = tokio::join!(create(&user, subtask("One")), create(&user, subtask("Two")));
    let mut places = [
        one?.expect("the first is added").sort_order,
        two?.expect("the second is added").sort_order,
    ];
    places.sort_unstable();

    assert_eq!(places, [0, 1]);

    Ok(())
}

/// A test has one connection, so two changes never overlap in it. What keeps them apart in use is this lock.
fn count_task_locks() -> Arc<AtomicUsize> {
    let locks = Arc::new(AtomicUsize::new(0));
    let seen = locks.clone();

    db::listen(move |query| {
        let sql = query.sql.to_lowercase().replace('"', "");
        if sql.contains("from tasks") && sql.contains("order by tasks.id") && sql.ends_with("for update") {
            seen.fetch_add(1, Ordering::Relaxed);
        }
    });

    locks
}

#[laravel::test]
async fn tasks_i05_a_reorder_locks_the_subtasks_in_one_order(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let a = Task::factory().subtask_of(&parent).create().await?;
    let b = Task::factory().subtask_of(&parent).create().await?;

    let locks = count_task_locks();
    assert!(matches!(reorder(&user, &parent, &[b.id, a.id]).await?, Write::Done));

    assert_eq!(locks.load(Ordering::Relaxed), 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b09_a_grouping_locks_its_tasks_and_leaves_a_grouped_one_alone(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let shared = Task::factory().create().await?.id;
    let one = Task::factory().create().await?.id;
    let two = Task::factory().create().await?.id;

    let locks = count_task_locks();
    let first = group(&user, "One".to_owned(), &[shared, one]).await?;
    assert_eq!(locks.load(Ordering::Relaxed), 1);
    let second = group(&user, "Two".to_owned(), &[two, shared]).await?;

    assert!(matches!((first, second), (Grouping::Done(_), Grouping::Refused(_))));
    assert_eq!(Task::query().filter(Task::parent_id.is_not_null()).count().await?, 2);

    Ok(())
}
