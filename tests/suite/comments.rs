use app::actions::comments::{self as actions, NewComment};
use app::http::handlers::{comment_likes, comment_pins, comments, kpis, people, sessions, tasks};
use app::models::{Comment, CommentLike, Kpi, Person, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;

fn record(task: &Task) -> laravel::Result<String> {
    Ok(format!("{}?view=all&panel={}", route!(tasks::index)?, task.id))
}

fn said(task: &Task, body: &str) -> serde_json::Value {
    json!({"entity_type": "task", "entity_id": task.id, "body": body})
}

async fn comments_on(task: &Task) -> laravel::Result<u64> {
    Comment::query().filter(Comment::entity_id.eq(task.id)).count().await
}

#[laravel::test]
async fn a_guest_cannot_comment(app: Application) -> laravel::Result<()> {
    let task = Task::factory().create().await?;

    app.post(route!(comments::store)?)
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
        app.post(route!(comments::store)?)
            .acting_as(&user)
            .from(&record(&task)?)
            .json(said(&task, body))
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

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .json(said(&task, "   "))
        .await
        .assert_invalid(&["body"]);

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .from(&record(&task)?)
        .json(said(&task, &"م".repeat(1001)))
        .await
        .assert_invalid(&["body"]);

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(said(&trashed, "Too late"))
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
        app.post(route!(comment_likes::store, &comment)?)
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

    app.delete(route!(comment_likes::destroy, &comment)?)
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

    app.post(route!(comment_pins::store, &first)?)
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

    app.post(route!(comment_pins::store, &second)?)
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

    app.delete(route!(comment_pins::destroy, &second)?)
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
async fn tasks_b21_a_comment_on_a_trashed_task_is_not_liked_or_pinned(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;
    let trashed = Task::factory().trashed().create().await?;
    let comment = comment_on(&task, "Agreed").await?;
    let buried = comment_on(&trashed, "Too late").await?;

    app.post(route!(comment_likes::store, &buried)?)
        .acting_as(&user)
        .await
        .assert_status(403);
    app.post(route!(comment_pins::store, &buried)?)
        .acting_as(&user)
        .await
        .assert_status(403);
    app.post(route!(comment_likes::store, &comment)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(comment_pins::store, &comment)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(CommentLike::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn ep_b53_a_comment_names_a_record_that_exists_and_takes_comments(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(json!({"entity_type": "invoice", "entity_id": task.id, "body": "Hello"}))
        .await
        .assert_status(404);
    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(json!({"entity_type": "person", "entity_id": task.id, "body": "Hello"}))
        .await
        .assert_status(404);
    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(json!({"body": "Hello"}))
        .await
        .assert_invalid(&["entity_type", "entity_id"]);

    assert_eq!(Comment::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn people_b14_a_person_takes_comments_likes_and_a_pin_until_trashed(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Noura" }).await?;
    let person = Person::factory().create().await?;
    let trashed = Person::factory().trashed().create().await?;
    let record = format!("{}?panel={}", route!(people::index)?, person.id);
    let about = |person: &Person| json!({"entity_type": "person", "entity_id": person.id, "body": "Met at the summit"});

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .from(&record)
        .json(about(&person))
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(about(&trashed))
        .await
        .assert_status(403);

    let comment = Comment::query().first_or_fail().await?;

    assert_eq!(comment.entity_type, "person");
    app.post(route!(comment_likes::store, &comment)?)
        .acting_as(&user)
        .from(&record)
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(comment_pins::store, &comment)?)
        .acting_as(&user)
        .from(&record)
        .await
        .assert_redirect_back_without_errors();

    app.get(&record)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.comments", 1)
        .equals("detail.can_comment", true)
        .equals("detail.comments.0.body", "Met at the summit")
        .equals("detail.comments.0.author.name", "Noura")
        .equals("detail.comments.0.likes", 1)
        .equals("detail.comments.0.pinned", true);

    Ok(())
}

#[laravel::test]
async fn kpis_b33_a_kpi_takes_comments_until_trashed(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Noura" }).await?;
    let kpi = Kpi::factory().create().await?;
    let trashed = Kpi::factory().trashed().create().await?;
    let record = format!("{}?panel={}", route!(kpis::index)?, kpi.id);
    let about = |kpi: &Kpi| json!({"entity_type": "kpi", "entity_id": kpi.id, "body": "Margins dipped in March"});

    app.post(route!(comments::store)?)
        .acting_as(&user)
        .from(&record)
        .json(about(&kpi))
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(comments::store)?)
        .acting_as(&user)
        .json(about(&trashed))
        .await
        .assert_status(403);

    app.get(&record)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.comments", 1)
        .equals("detail.can_comment", true)
        .equals("detail.comments.0.body", "Margins dipped in March")
        .equals("detail.comments.0.author.name", "Noura");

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

        app.post(route!(comment_pins::store, &comment)?)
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

#[laravel::test]
async fn ep_b54_a_page_with_comments_offers_everyone_to_mention(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(Person::factory() { full_name: "Ali Hassan" }).await?;

    for page in [route!(tasks::index)?, route!(people::index)?, route!(kpis::index)?] {
        let rendered = app.get(page).acting_as(&user).await.assert_inertia();

        rendered.missing("mentionable").deferred("default", &["mentionable"]);

        rendered
            .load_deferred_props()
            .await
            .has_count("mentionable", 1)
            .equals("mentionable.0.full_name", "Ali Hassan");
    }

    Ok(())
}

#[laravel::test]
async fn ep_b55_a_comment_is_deleted_by_its_writer_or_an_administrator(app: Application) -> laravel::Result<()> {
    let writer = User::factory().create().await?;
    let other = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let task = Task::factory().create().await?;
    let written = |body: &'static str| {
        create!(Comment {
            entity_type: "task",
            entity_id: task.id,
            body: body,
            created_by: writer.id,
        })
    };
    let (first, second) = (written("Mine").await?, written("Also mine").await?);

    create!(CommentLike {
        comment_id: first.id,
        user_id: other.id,
    })
    .await?;

    // Someone else's comment is not theirs to delete, and the page says so.
    app.delete(route!(comments::destroy, &first)?)
        .acting_as(&other)
        .await
        .assert_status(403);
    app.get(record(&task)?)
        .acting_as(&other)
        .await
        .assert_inertia()
        .has_count("detail.comments", 2)
        .equals("detail.comments.0.can_delete", false);
    app.get(record(&task)?)
        .acting_as(&writer)
        .await
        .assert_inertia()
        .equals("detail.comments.0.can_delete", true);

    for (member, comment) in [(&writer, &first), (&admin, &second)] {
        app.delete(route!(comments::destroy, comment)?)
            .acting_as(member)
            .from(&record(&task)?)
            .await
            .assert_redirect_back_without_errors();
    }

    assert_eq!(comments_on(&task).await?, 0);
    assert_eq!(CommentLike::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn ep_b55_the_actions_refuse_a_record_that_takes_no_comments(_app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let task = Task::factory().create().await?;
    let on = |entity_type: &str, entity_id| NewComment {
        entity_type: entity_type.to_owned(),
        entity_id,
        body: "Hello".to_owned(),
    };

    let comment = actions::create_comment(&user, on("task", task.id)).await?;
    Task::query()
        .filter(Task::id.eq(task.id))
        .update()
        .deleted_at(laravel::now())
        .await?;

    assert!(actions::add(&user, on("task", task.id)).await.is_err());
    assert!(actions::add(&user, on("task", laravel::str::uuid7())).await.is_err());
    assert!(actions::add(&user, on("note", task.id)).await.is_err());
    assert!(actions::like(&user, &comment).await.is_err());
    assert!(actions::unlike(&user, &comment).await.is_err());
    assert!(actions::pin(&user, &comment, true).await.is_err());
    assert!(actions::delete(&user, &comment).await.is_err());

    Ok(())
}
