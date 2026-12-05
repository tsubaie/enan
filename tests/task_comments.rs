use app::http::handlers::{sessions, task_comment_likes, task_comment_pins, task_comments, tasks};
use app::models::{Comment, CommentLike, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;

fn record(task: &Task) -> laravel::Result<String> {
    Ok(format!("{}?view=all&panel={}", route!(tasks::index)?, task.id))
}

async fn comments_on(task: &Task) -> laravel::Result<u64> {
    Comment::query().filter(Comment::entity_id.eq(task.id)).count().await
}

#[laravel::test]
async fn a_guest_cannot_comment(app: Application) -> laravel::Result<()> {
    let task = Task::factory().create().await?;

    app.post(route!(task_comments::store, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(comments_on(&task).await?, 0);

    Ok(())
}

#[laravel::test]
async fn tasks_b20_a_record_lists_its_comments_newest_first_with_their_authors(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Noura" }).await?;
    let task = Task::factory().create().await?;
    let other = Task::factory().create().await?;

    for body in ["Waiting for the bank", "  The bank answered  "] {
        app.post(route!(task_comments::store, &task)?)
            .acting_as(&user)
            .from(&record(&task)?)
            .json(json!({"body": body}))
            .await
            .assert_redirect_back_without_errors();
    }

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.comments", 2)
        .equals("detail.can_comment", true)
        .equals("detail.max_pinned_comments", 1)
        .equals("detail.comments.0.body", "The bank answered")
        .equals("detail.comments.0.author.name", "Noura")
        .has("detail.comments.0.created_at")
        .equals("detail.comments.1.body", "Waiting for the bank");

    app.get(record(&other)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.comments", 0);

    Ok(())
}

#[laravel::test]
async fn tasks_b20_an_empty_or_overlong_comment_and_a_comment_on_a_trashed_task_are_refused(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let trashed = Task::factory().trashed().create().await?;

    app.post(route!(task_comments::store, &task)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .json(json!({"body": "   "}))
        .await
        .assert_invalid(&["body"]);

    app.post(route!(task_comments::store, &task)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .json(json!({"body": "م".repeat(1001)}))
        .await
        .assert_invalid(&["body"]);

    app.post(route!(task_comments::store, &trashed)?)
        .acting_as(&user)
        .json(json!({"body": "Too late"}))
        .await
        .assert_status(403);

    assert_eq!(comments_on(&task).await? + comments_on(&trashed).await?, 0);

    Ok(())
}

async fn comment_on(task: &Task, body: &'static str) -> laravel::Result<Comment> {
    create!(Comment {
        entity_type: "task",
        entity_id: task.id,
        body: body,
    })
    .await
}

#[laravel::test]
async fn tasks_b21_a_member_likes_a_comment_once_and_takes_it_back(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let comment = comment_on(&task, "Agreed").await?;

    for member in [&user, &user, &other] {
        app.post(route!(task_comment_likes::store, &task, &comment)?)
            .acting_as(member)
            .from(&record(&task)?)
            .await
            .assert_redirect_back_without_errors();
    }

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.comments.0.likes", 2)
        .equals("detail.comments.0.liked", true);

    app.delete(route!(task_comment_likes::destroy, &task, &comment)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .await
        .assert_redirect_back_without_errors();

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.comments.0.likes", 1)
        .equals("detail.comments.0.liked", false);

    Ok(())
}

#[laravel::test]
async fn tasks_b21_a_pinned_comment_leads_the_list_and_a_new_pin_takes_its_place(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let first = comment_on(&task, "Decision: approved").await?;

    comment_on(&task, "Thanks").await?;

    app.post(route!(task_comment_pins::store, &task, &first)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .await
        .assert_redirect_back_without_errors();

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.comments.0.body", "Decision: approved")
        .equals("detail.comments.0.pinned", true)
        .equals("detail.comments.1.pinned", false);

    // The record holds one pin (COMMENTS_MAX_PINNED): pinning another moves it.
    let second = Comment::query()
        .filter(Comment::body.eq("Thanks"))
        .first_or_fail()
        .await?;

    app.post(route!(task_comment_pins::store, &task, &second)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .await
        .assert_redirect_back_without_errors();

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.comments.0.body", "Thanks")
        .equals("detail.comments.0.pinned", true)
        .equals("detail.comments.1.pinned", false);

    app.delete(route!(task_comment_pins::destroy, &task, &second)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .await
        .assert_redirect_back_without_errors();

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.comments.0.pinned", false)
        .equals("detail.comments.1.pinned", false);

    Ok(())
}

#[laravel::test]
async fn tasks_b21_a_comment_is_liked_or_pinned_only_through_its_own_live_task(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let stranger = Task::factory().create().await?;
    let trashed = Task::factory().trashed().create().await?;
    let comment = comment_on(&task, "Agreed").await?;
    let buried = comment_on(&trashed, "Too late").await?;

    app.post(route!(task_comment_likes::store, &stranger, &comment)?)
        .acting_as(&user)
        .await
        .assert_status(404);
    app.post(route!(task_comment_pins::store, &stranger, &comment)?)
        .acting_as(&user)
        .await
        .assert_status(404);
    app.post(route!(task_comment_likes::store, &trashed, &buried)?)
        .acting_as(&user)
        .await
        .assert_status(403);
    app.post(route!(task_comment_likes::store, &task, &comment)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(CommentLike::query().count().await?, 0);

    Ok(())
}

fn two_pins() -> Application {
    app::testing::configure().with_env("COMMENTS_MAX_PINNED", "2").create()
}

#[laravel::test(app = two_pins)]
async fn tasks_b21_a_record_that_holds_two_pins_lets_the_oldest_go_for_a_third(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    for body in ["First", "Second", "Third"] {
        let comment = comment_on(&task, body).await?;

        app.post(route!(task_comment_pins::store, &task, &comment)?)
            .acting_as(&user)
            .from(&record(&task)?)
            .await
            .assert_redirect_back_without_errors();
        app.travel(1.minute());
    }

    let mut pinned: Vec<String> = Comment::query()
        .filter(Comment::pinned_at.is_not_null())
        .get()
        .await?
        .into_iter()
        .map(|comment| comment.body)
        .collect();

    pinned.sort();
    assert_eq!(pinned, ["Second", "Third"]);

    app.get(record(&task)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.max_pinned_comments", 2);

    Ok(())
}
