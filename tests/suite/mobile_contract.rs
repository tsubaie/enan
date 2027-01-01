use std::collections::BTreeSet;

use app::actions::comments::{self, NewComment};
use app::actions::mobile::{self, SCOPE};
use app::http::api_document;
use app::models::{Committee, CommitteeDecision, Kpi, LoginSession, Person, Task, User};
use laravel::auth::PersonalAccessToken;
use laravel::http::Method;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

/// The example pair of RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const OP: &str = "0195c1f0-0000-7000-8000-000000000003";

/// The API's other callers are the web's own pages, which are updated together with the server.
const FOR_THE_WEB: [&str; 2] = ["/api/v1/assistant/", "/api/v1/voice-uploads"];

/// A phone that holds every answer it gets against the document.
struct Phone<'a> {
    app: &'a Application,
    token: String,
    document: Value,
    /// The operations that were answered with what they are for.
    answered: BTreeSet<String>,
    edits: u32,
}

impl<'a> Phone<'a> {
    async fn of(app: &'a Application, user: &User) -> laravel::Result<Self> {
        let token = PersonalAccessToken::create(user, "iPhone").scopes([SCOPE]).await?;

        Ok(Self {
            app,
            token: token.plain_text().to_owned(),
            document: api_document::document(),
            answered: BTreeSet::new(),
            edits: 0,
        })
    }

    async fn get(&mut self, pattern: &str, path: &str) -> Value {
        let response = self.app.get(format!("/api/v1{path}")).token(&self.token).await;

        self.check("get", pattern, &response)
    }

    /// Each edit has a key of its own.
    async fn send(&mut self, method: Method, pattern: &str, path: &str, body: Value) -> Value {
        self.edits += 1;
        let path = format!("/api/v1{path}");
        let request = match method {
            Method::POST => self.app.post(path),
            Method::PATCH => self.app.patch(path),
            _ => self.app.delete(path),
        };
        let response = request
            .token(&self.token)
            .header("idempotency-key", format!("0195c1f0-0000-7000-8000-{:012}", self.edits))
            .json(body)
            .await;

        self.check(&method.as_str().to_lowercase(), pattern, &response)
    }

    fn check(&mut self, method: &str, pattern: &str, response: &TestResponse) -> Value {
        let status = response.status();
        let operation = &self.document["paths"][pattern][method];
        let described = &operation["responses"][status.as_str()];
        assert!(
            described.is_object(),
            "{method} {pattern} answered {status}, which the document does not have: {}",
            response.text(),
        );

        if status.is_success() {
            self.answered
                .insert(operation["operationId"].as_str().unwrap_or_default().to_owned());
        }
        let Some(schema) = described.pointer("/content/application~1json/schema") else {
            assert_eq!(
                response.text(),
                "",
                "{method} {pattern} has an answer without a description"
            );
            return Value::Null;
        };

        let answer = response.json();
        let mut schema = schema.clone();
        schema["components"] = self.document["components"].clone();
        close(&mut schema);
        let validator = jsonschema::options()
            .should_validate_formats(true)
            .build(&schema)
            .expect("the document has a valid schema");
        let errors: Vec<String> = validator
            .iter_errors(&answer)
            .map(|error| format!("{}: {error}", error.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{method} {pattern} {status}: {errors:#?}");

        answer
    }
}

/// A phone skips a field it does not know. Here it is one that somebody forgot to describe.
fn close(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            if fields.get("properties").is_some_and(Value::is_object) && !fields.contains_key("additionalProperties") {
                fields.insert("additionalProperties".to_owned(), false.into());
            }
            fields.values_mut().for_each(close);
        }
        Value::Array(items) => items.iter_mut().for_each(close),
        _ => {}
    }
}

#[laravel::test]
async fn mobile_b21_the_committed_document_is_the_one_the_code_makes() {
    let committed = std::fs::read_to_string(api_document::PATH).unwrap_or_default();
    let committed: Value = serde_json::from_str(&committed).unwrap_or_default();

    assert!(
        committed == api_document::document(),
        "{} is out of date: run `laravel api:document` and commit it",
        api_document::PATH,
    );
}

#[laravel::test]
async fn mobile_b21_every_address_the_phone_calls_is_in_the_document(app: Application) {
    let routes: BTreeSet<String> = app
        .routes()
        .iter()
        .filter(|route| route.uri.starts_with("/api/v1/"))
        .filter(|route| route.uri != "/api/v1/{fallback}")
        .filter(|route| !FOR_THE_WEB.iter().any(|web| route.uri.starts_with(web)))
        .flat_map(|route| {
            route
                .methods
                .iter()
                .filter(|method| *method != "HEAD")
                .map(|method| format!("{method} {}", route.uri))
        })
        .collect();
    let document = api_document::document();
    let described: BTreeSet<String> = document["paths"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(path, operations)| {
            operations
                .as_object()
                .into_iter()
                .flatten()
                .map(move |(method, _)| format!("{} /api/v1{path}", method.to_uppercase()))
        })
        .collect();

    assert_eq!(described, routes);
}

#[laravel::test]
async fn mobile_b21_every_answer_is_as_the_document_says(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let person = create!(Person::factory().assignable() { user_id: user.id }).await?;
    let committee = Committee::factory().create().await?;
    let today = laravel::now().in_tz("UTC")?.date();
    create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "DEC-001",
        title: "Approve the budget",
        decision_date: today,
    })
    .await?;
    Kpi::factory().owned_by(&person).create().await?;
    let task = create!(Task::factory().due(today).owned_by(&person) { committee_id: committee.id }).await?;
    Task::factory().subtask_of(&task).create().await?;
    Task::factory().due(today.saturating_sub(40.days())).create().await?;
    comments::add(
        &user,
        NewComment {
            entity_type: "task".to_owned(),
            entity_id: task.id,
            body: "Ask finance first".to_owned(),
        },
    )
    .await?;
    let mut phone = Phone::of(&app, &user).await?;

    phone.get("/workspace", "/workspace").await;
    phone.get("/me", "/me").await;
    phone.get("/assignees", "/assignees").await;
    phone.get("/tasks", "/tasks?view=all&sort=title").await;
    phone.get("/tasks", &format!("/tasks?q={}", "a".repeat(201))).await;
    phone.get("/tasks/{task}", &format!("/tasks/{OP}")).await;

    let one = format!("/tasks/{}", task.id);
    let completion = format!("{one}/completion");
    let reopening = format!("{one}/reopening");
    let edit = json!({ "revision": 1, "title": "Budget", "priority": "high", "description": null });
    phone.send(Method::PATCH, "/tasks/{task}", &one, edit).await;
    phone
        .send(
            Method::PATCH,
            "/tasks/{task}",
            &one,
            json!({ "revision": 1, "title": "Late" }),
        )
        .await;
    let refused = phone
        .send(
            Method::POST,
            "/tasks/{task}/completion",
            &completion,
            json!({ "revision": 2, "op": OP }),
        )
        .await;
    assert_eq!(refused["open_subtasks"], 1);
    let home = phone.get("/home", "/home").await;
    for section in [
        "/overdue/items/0",
        "/today/items/0",
        "/week_tasks/0",
        "/kpis/items/0",
        "/decisions/items/0",
    ] {
        assert!(home.pointer(section).is_some(), "Home has no {section} to check");
    }
    let detail = phone.get("/tasks/{task}", &one).await;
    for part in [
        "/subtasks/0",
        "/comments/0",
        "/activity/0/changes",
        "/owner/id",
        "/committee/id",
    ] {
        assert!(detail.pointer(part).is_some(), "the task has no {part} to check");
    }

    let force = json!({ "revision": 2, "op": OP, "force": true });
    phone
        .send(Method::POST, "/tasks/{task}/completion", &completion, force)
        .await;
    phone
        .send(
            Method::DELETE,
            "/tasks/{task}/completion",
            &completion,
            json!({ "op": OP }),
        )
        .await;
    let done = phone
        .send(
            Method::POST,
            "/tasks/{task}/completion",
            &completion,
            json!({ "revision": 4, "op": "0195c1f0-0000-7000-8000-000000000004", "force": true }),
        )
        .await;
    phone
        .send(
            Method::POST,
            "/tasks/{task}/reopening",
            &reopening,
            json!({ "revision": done["revision"] }),
        )
        .await;

    LoginSession::factory().named("laptop").of(&user).create().await?;
    PersonalAccessToken::create(&user, "iPad").scopes([SCOPE]).await?;
    let devices = phone.get("/devices", "/devices").await;
    assert!(devices.pointer("/browsers/0").is_some());
    let other = devices["phones"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|phone| phone["current"] == false)
        .map(|phone| format!("/devices/phones/{}", phone["id"]))
        .expect("the other phone");
    phone
        .send(Method::DELETE, "/devices/phones/{phone}", &other, json!({}))
        .await;
    phone
        .send(Method::DELETE, "/devices/phones/{phone}", &other, json!({}))
        .await;
    phone
        .send(
            Method::DELETE,
            "/devices/browsers/{session}",
            "/devices/browsers/laptop",
            json!({}),
        )
        .await;
    phone
        .send(Method::DELETE, "/devices", "/devices", json!({ "current": "wrong" }))
        .await;
    phone
        .send(Method::DELETE, "/devices", "/devices", json!({ "current": "password" }))
        .await;

    let user = User::query().filter(User::id.eq(user.id)).first_or_fail().await?;
    let code = mobile::approve(&user, CHALLENGE).await?.expect("a code");
    let exchange = json!({ "code": code, "code_verifier": VERIFIER, "device_name": "iPhone" });
    phone.send(Method::POST, "/tokens", "/tokens", exchange.clone()).await;
    phone.send(Method::POST, "/tokens", "/tokens", exchange).await;
    phone
        .send(Method::DELETE, "/tokens/current", "/tokens/current", json!({}))
        .await;
    phone.get("/me", "/me").await;

    let described: BTreeSet<String> = phone.document["paths"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(_, operations)| operations.as_object().into_iter().flatten())
        .filter_map(|(_, operation)| operation["operationId"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(phone.answered, described, "each operation needs an answer to check");

    Ok(())
}
