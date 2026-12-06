use app::http::handlers::{note_tasks, notes, sessions, tasks};
use app::models::{AuditEntry, Note, Task, User};
use laravel::testing::prelude::*;

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

#[laravel::test]
async fn a_guest_cannot_change_a_notes_tasks(app: Application) -> laravel::Result<()> {
    let note = Note::factory().create().await?;
    let task = Task::factory().create().await?;

    app.post(route!(note_tasks::store, &note)?)
        .form([("title", "Call the bank")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(note_tasks::update, note.id, task.id)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(note_tasks::destroy, note.id, task.id)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Task::query().count().await?, 1);
    assert_eq!(reloaded(&task).await?.source_note_id, None);

    Ok(())
}

#[laravel::test]
async fn notes_b09_a_task_added_in_a_note_names_it_and_is_listed_and_counted(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Board").create().await?;
    Task::factory()
        .titled("Done already")
        .from_note(&note)
        .completed()
        .create()
        .await?;
    Task::factory().from_note(&note).trashed().create().await?;

    app.post(route!(note_tasks::store, &note)?)
        .acting_as(&user)
        .form([("title", " ")])
        .await
        .assert_invalid(&["title"]);
    app.post(route!(note_tasks::store, &note)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .form([("title", "Call the bank")])
        .await
        .assert_redirect_to(route!(notes::index)?);

    let added = Task::query()
        .filter(Task::title.eq("Call the bank"))
        .first_or_fail()
        .await?;
    assert_eq!(added.source_note_id, Some(note.id));
    assert_eq!(added.created_by, Some(user.id));

    app.get(format!("{}?panel={}", route!(notes::index)?, note.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        // Open ones first; the one in the trash is not the note's to show.
        .equals("detail.tasks.0.title", "Call the bank")
        .equals("detail.tasks.1.title", "Done already")
        .missing("detail.tasks.2")
        .equals("notes.data.0.open_tasks", 1)
        .equals("notes.data.0.done_tasks", 1);

    // TASKS-B22: the task says where it came from.
    app.get(format!("{}?view=all&panel={}", route!(tasks::index)?, added.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.source_note.title", "Board")
        .equals("detail.source_note.deleted", false);

    Ok(())
}

#[laravel::test]
async fn tasks_b22_only_an_open_task_on_its_own_and_from_no_note_can_be_attached(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().create().await?;
    let other = Note::factory().create().await?;
    let free = Task::factory().titled("Free").create().await?;
    let done = Task::factory().completed().create().await?;
    let parent = Task::factory().titled("Parent").create().await?;
    let child = Task::factory().subtask_of(&parent).create().await?;
    let taken = Task::factory().from_note(&other).create().await?;
    let attach = |task: &Task| {
        app.put(route!(note_tasks::update, note.id, task.id).unwrap())
            .acting_as(&user)
    };

    for refused in [&done, &child, &taken] {
        attach(refused).await.assert_invalid(&["task"]);
    }
    assert_eq!(reloaded(&taken).await?.source_note_id, Some(other.id));

    // The picker offers what the rule lets through, and not a task that holds subtasks, loaded on demand.
    app.get(route!(notes::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .missing("attachable_tasks")
        .reload_only(&["attachable_tasks"])
        .await
        .equals("attachable_tasks.0.title", "Free")
        .missing("attachable_tasks.1");

    attach(&free).await.assert_redirect();

    let linked = reloaded(&free).await?;
    assert_eq!(linked.source_note_id, Some(note.id));
    assert_eq!(linked.revision, 2);

    app.delete(route!(note_tasks::destroy, other.id, free.id)?)
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(reloaded(&free).await?.source_note_id, Some(note.id));

    app.delete(route!(note_tasks::destroy, note.id, free.id)?)
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(reloaded(&free).await?.source_note_id, None);

    let history: Vec<String> = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(free.id))
        .order_by(AuditEntry::id)
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.action)
        .collect();
    assert_eq!(history, ["task.note_linked", "task.note_unlinked"]);

    Ok(())
}

#[laravel::test]
async fn notes_i06_a_note_in_the_trash_keeps_its_tasks_and_takes_no_more(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Gone").trashed().create().await?;
    let kept = Task::factory().titled("Kept").from_note(&note).create().await?;
    let free = Task::factory().create().await?;

    app.post(route!(note_tasks::store, &note)?)
        .acting_as(&user)
        .form([("title", "Late idea")])
        .await
        .assert_invalid(&["title"]);
    app.put(route!(note_tasks::update, note.id, free.id)?)
        .acting_as(&user)
        .await
        .assert_invalid(&["task"]);

    app.get(format!("{}?view=all&q=Kept&panel={}", route!(tasks::index)?, kept.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.source_note.title", "Gone")
        .equals("detail.source_note.deleted", true)
        .equals("tasks.data.0.source_note.deleted", true);

    Ok(())
}
