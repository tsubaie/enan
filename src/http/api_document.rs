use std::collections::BTreeMap;

use laravel::str::Uuid;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use schemars::{JsonSchema, Schema};
use serde_json::{Map, Value, json};

use crate::actions::committees::{CommitteeDetail, CommitteeFilters, DecisionDetail};
use crate::actions::kpis::{KpiDetail, KpiFilters};
use crate::actions::notes::{NoteDetail, NoteFilters};
use crate::actions::notifications::Feed;
use crate::actions::people::{Assignee, PersonDetail, PersonFilters};
use crate::actions::tasks::{AtRevision, EditTask, NewTask, TaskDetail, TaskFilters};
use crate::http::handlers::api_committees::Committees;
use crate::http::handlers::api_decisions::EditDecision;
use crate::http::handlers::api_home::HomeAnswer;
use crate::http::handlers::api_kpis::Kpis;
use crate::http::handlers::api_notes::Notes;
use crate::http::handlers::api_notifications::Unread;
use crate::http::handlers::api_people::People;
use crate::http::handlers::api_task_completions::CompletionRefusal;
use crate::http::handlers::api_tasks::Tasks;
use crate::http::handlers::app_tokens::{Exchange, Issued};
use crate::http::handlers::devices::{Devices, SignOutElsewhere};
use crate::http::handlers::me::Me;
use crate::http::handlers::notification_read_all::ReadAll;
use crate::http::handlers::notifications::NotificationFilters;
use crate::http::handlers::task_completions::{CompleteTask, UndoCompletion};
use crate::http::handlers::task_promotions::PromoteTask;
use crate::http::handlers::task_restorations::RestoreTask;
use crate::http::handlers::tasks::DeleteTask;
use crate::http::handlers::workspace::{API_VERSION, Workspace};

/// Where the document is kept, for the app's build and for the check on breaking changes.
pub const PATH: &str = "docs/api/v1.json";

/// MOBILE-B21: the OpenAPI document of what the app calls, made from the types that the handlers answer with.
pub fn document() -> Value {
    let mut schemas = Schemas::new();
    let mut paths: BTreeMap<&str, Map<String, Value>> = BTreeMap::new();

    for operation in operations() {
        let described = operation.describe(&mut schemas);
        paths
            .entry(operation.path)
            .or_default()
            .insert(operation.method.to_owned(), described);
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Enan mobile API",
            "version": API_VERSION.to_string(),
            "description": "What the Enan app for phones calls on a member's own installation. Made from the code by `laravel api:document`; do not edit it by hand.",
        },
        "servers": [{
            "url": "https://{installation}/api/v1",
            "variables": { "installation": { "default": "enan.example.com" } },
        }],
        "security": [{ "token": [] }],
        "paths": paths,
        "components": {
            "securitySchemes": {
                "token": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "A token from `POST /tokens`. It starts with `enan_`.",
                },
            },
            "schemas": schemas.into_definitions(),
        },
    })
}

fn operations() -> Vec<Operation> {
    vec![
        Operation::new("get", "/workspace", "showWorkspace", "Say that the address is an Enan")
            .signed_out()
            .answers::<Workspace>(),
        Operation::new(
            "post",
            "/tokens",
            "createToken",
            "Exchange the code of a sign-in for a token",
        )
        .signed_out()
        .takes::<Exchange>()
        .answers::<Issued>(),
        Operation::new("delete", "/tokens/current", "deleteCurrentToken", "Sign this phone out"),
        Operation::new("get", "/me", "showMe", "The member, and what the app may offer them").answers::<Me>(),
        Operation::new("get", "/home", "showHome", "Home, with the tasks of the week").answers::<HomeAnswer>(),
        Operation::new(
            "get",
            "/assignees",
            "listAssignees",
            "The people a task can be given to",
        )
        .answers::<Vec<Assignee>>(),
        Operation::new(
            "get",
            "/tasks",
            "listTasks",
            "A page of tasks, with the count of every view",
        )
        .filtered_by::<TaskFilters>()
        .in_pages()
        .answers::<Tasks>(),
        Operation::new(
            "post",
            "/tasks",
            "createTask",
            "Make a task, or a subtask of the parent it names",
        )
        .sent_once()
        .takes::<NewTask>()
        .answers::<TaskDetail>(),
        Operation::new("get", "/tasks/{task}", "showTask", "One task")
            .on::<Uuid>("task")
            .answers::<TaskDetail>(),
        Operation::new(
            "patch",
            "/tasks/{task}",
            "updateTask",
            "Change the fields that are sent",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<EditTask>()
        .answers::<TaskDetail>(),
        Operation::new(
            "delete",
            "/tasks/{task}",
            "deleteTask",
            "Move a task and its subtasks to the trash",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<DeleteTask>()
        .answers::<TaskDetail>(),
        Operation::new("post", "/tasks/{task}/completion", "completeTask", "Complete a task")
            .on::<Uuid>("task")
            .sent_once()
            .takes::<CompleteTask>()
            .answers::<TaskDetail>()
            .refuses_with::<CompletionRefusal>(),
        Operation::new(
            "delete",
            "/tasks/{task}/completion",
            "undoTaskCompletion",
            "Undo a completion",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<UndoCompletion>()
        .answers::<TaskDetail>(),
        Operation::new(
            "post",
            "/tasks/{task}/reopening",
            "reopenTask",
            "Reopen a finished task",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<AtRevision>()
        .answers::<TaskDetail>(),
        Operation::new(
            "post",
            "/tasks/{task}/restoration",
            "restoreTask",
            "Bring back what one deletion removed",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<RestoreTask>()
        .answers::<TaskDetail>(),
        Operation::new(
            "post",
            "/tasks/{task}/promotion",
            "promoteTask",
            "Make a subtask a task of its own",
        )
        .on::<Uuid>("task")
        .sent_once()
        .takes::<PromoteTask>()
        .answers::<TaskDetail>(),
        Operation::new(
            "get",
            "/notes",
            "listNotes",
            "A page of notes, with the count of every view",
        )
        .filtered_by::<NoteFilters>()
        .in_pages()
        .answers::<Notes>(),
        Operation::new("get", "/notes/{note}", "showNote", "One note")
            .on::<Uuid>("note")
            .answers::<NoteDetail>(),
        Operation::new(
            "get",
            "/kpis",
            "listKpis",
            "A page of KPIs, with the count of every view",
        )
        .filtered_by::<KpiFilters>()
        .in_pages()
        .answers::<Kpis>(),
        Operation::new("get", "/kpis/{kpi}", "showKpi", "One KPI")
            .on::<Uuid>("kpi")
            .answers::<KpiDetail>(),
        Operation::new(
            "get",
            "/committees",
            "listCommittees",
            "A page of committees, with the count of every view",
        )
        .filtered_by::<CommitteeFilters>()
        .in_pages()
        .answers::<Committees>(),
        Operation::new(
            "get",
            "/committees/{committee}",
            "showCommittee",
            "One committee, with its members, decisions, tasks and notes",
        )
        .on::<Uuid>("committee")
        .answers::<CommitteeDetail>(),
        Operation::new(
            "get",
            "/people",
            "listPeople",
            "A page of people, with the count of every view",
        )
        .filtered_by::<PersonFilters>()
        .in_pages()
        .answers::<People>(),
        Operation::new("get", "/people/{person}", "showPerson", "One person")
            .on::<Uuid>("person")
            .answers::<PersonDetail>(),
        Operation::new(
            "get",
            "/decisions/{committee_decision}",
            "showDecision",
            "One decision, with its committee",
        )
        .on::<Uuid>("committee_decision")
        .answers::<DecisionDetail>(),
        Operation::new(
            "patch",
            "/decisions/{committee_decision}",
            "updateDecision",
            "Change a decision's status",
        )
        .on::<Uuid>("committee_decision")
        .sent_once()
        .takes::<EditDecision>()
        .answers::<DecisionDetail>(),
        Operation::new(
            "get",
            "/notifications",
            "listNotifications",
            "The latest notifications, and how many are unread",
        )
        .filtered_by::<NotificationFilters>()
        .answers::<Feed>(),
        Operation::new(
            "post",
            "/notifications/{notification}/read",
            "readNotification",
            "Mark one as read",
        )
        .on::<Uuid>("notification")
        .sent_once()
        .answers::<Unread>(),
        Operation::new(
            "post",
            "/notifications/read-all",
            "readAllNotifications",
            "Mark all as read, or those of one kind",
        )
        .sent_once()
        .takes::<ReadAll>()
        .answers::<Unread>(),
        Operation::new("get", "/devices", "listDevices", "Where the member is signed in").answers::<Devices>(),
        Operation::new("delete", "/devices", "deleteOtherDevices", "Sign out everywhere else")
            .takes::<SignOutElsewhere>(),
        Operation::new(
            "delete",
            "/devices/browsers/{session}",
            "deleteBrowser",
            "Sign a browser out",
        )
        .on::<String>("session"),
        Operation::new("delete", "/devices/phones/{phone}", "deletePhone", "Sign a phone out").on::<i64>("phone"),
    ]
}

type Describe = fn(&mut SchemaGenerator) -> Schema;

struct Operation {
    method: &'static str,
    path: &'static str,
    id: &'static str,
    summary: &'static str,
    signed_in: bool,
    sent_once: bool,
    record: Option<(&'static str, Describe)>,
    filters: Option<Describe>,
    in_pages: bool,
    input: Option<Describe>,
    answer: Option<Describe>,
    refusal: Describe,
}

impl Operation {
    fn new(method: &'static str, path: &'static str, id: &'static str, summary: &'static str) -> Self {
        Self {
            method,
            path,
            id,
            summary,
            signed_in: true,
            sent_once: false,
            record: None,
            filters: None,
            in_pages: false,
            input: None,
            answer: None,
            refusal: SchemaGenerator::subschema_for::<Refusal>,
        }
    }

    fn signed_out(self) -> Self {
        Self {
            signed_in: false,
            ..self
        }
    }

    /// MOBILE-B20: the edit carries an ID of its own.
    fn sent_once(self) -> Self {
        Self {
            sent_once: true,
            ..self
        }
    }

    fn on<T: JsonSchema>(self, parameter: &'static str) -> Self {
        Self {
            record: Some((parameter, SchemaGenerator::subschema_for::<T>)),
            ..self
        }
    }

    fn filtered_by<T: JsonSchema>(self) -> Self {
        Self {
            filters: Some(T::json_schema),
            ..self
        }
    }

    fn in_pages(self) -> Self {
        Self { in_pages: true, ..self }
    }

    fn takes<T: JsonSchema>(self) -> Self {
        Self {
            input: Some(SchemaGenerator::subschema_for::<T>),
            ..self
        }
    }

    fn answers<T: JsonSchema>(self) -> Self {
        Self {
            answer: Some(SchemaGenerator::subschema_for::<T>),
            ..self
        }
    }

    fn refuses_with<T: JsonSchema>(self) -> Self {
        Self {
            refusal: SchemaGenerator::subschema_for::<T>,
            ..self
        }
    }

    fn describe(&self, schemas: &mut Schemas) -> Value {
        let mut operation = json!({
            "operationId": self.id,
            "summary": self.summary,
            "responses": self.responses(schemas),
        });
        let parameters = self.parameters(schemas);

        if !parameters.is_empty() {
            operation["parameters"] = parameters.into();
        }
        if let Some(input) = self.input {
            operation["requestBody"] = json!({
                "required": true,
                "content": { "application/json": { "schema": input(&mut schemas.inputs) } },
            });
        }
        if !self.signed_in {
            operation["security"] = json!([]);
        }

        operation
    }

    fn parameters(&self, schemas: &mut Schemas) -> Vec<Value> {
        let mut parameters = Vec::new();

        if let Some((name, describe)) = self.record {
            parameters.push(json!({
                "name": name,
                "in": "path",
                "required": true,
                "schema": describe(&mut schemas.inputs),
            }));
        }
        if self.sent_once {
            parameters.push(json!({
                "name": "Idempotency-Key",
                "in": "header",
                "required": true,
                "description": "The ID that the phone gave this edit. The same edit sent again has the same one.",
                "schema": schemas.inputs.subschema_for::<Uuid>(),
            }));
        }
        if let Some(describe) = self.filters {
            let filters = describe(&mut schemas.inputs);
            let fields = filters.get("properties").and_then(Value::as_object);

            parameters.extend(
                fields
                    .into_iter()
                    .flatten()
                    .map(|(name, schema)| json!({ "name": name, "in": "query", "schema": given(schema) })),
            );
        }
        if self.in_pages {
            parameters.push(json!({
                "name": "page",
                "in": "query",
                "schema": { "type": "integer", "minimum": 1 },
            }));
        }

        parameters
    }

    fn responses(&self, schemas: &mut Schemas) -> Value {
        let mut responses = Map::new();
        let failure = SchemaGenerator::subschema_for::<Failure>;

        match self.answer {
            Some(answer) => responses.insert("200".to_owned(), schemas.response("Done", answer)),
            None => responses.insert("204".to_owned(), json!({ "description": "Done" })),
        };
        if self.signed_in {
            responses.insert("401".to_owned(), schemas.response("Not signed in any more", failure));
            responses.insert("403".to_owned(), schemas.response("Not allowed", failure));
        }
        if self.record.is_some() {
            responses.insert(
                "404".to_owned(),
                schemas.response("Missing, or hidden from the member", failure),
            );
        }
        if self.input.is_some() || self.filters.is_some() || self.sent_once {
            responses.insert(
                "422".to_owned(),
                schemas.response("Refused, and nothing changed", self.refusal),
            );
        }
        let mut busy = schemas.response("Too many calls", failure);
        busy["headers"] = json!({
            "Retry-After": {
                "description": "How many seconds to wait.",
                "schema": { "type": "integer" },
            },
        });
        responses.insert("429".to_owned(), busy);

        responses.into()
    }
}

/// A filter is given or left out: an address has no way to write the `null` of an `Option`.
fn given(schema: &Value) -> Value {
    if let Some(choices) = schema.get("anyOf").and_then(Value::as_array) {
        return choices[0].clone();
    }
    let mut schema = schema.clone();
    if let Some(kinds) = schema.get("type").and_then(Value::as_array) {
        schema["type"] = kinds[0].clone();
    }

    schema
}

/// What a call gets that was not answered.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "the framework writes it")]
struct Failure {
    message: String,
}

/// What an input gets that was refused: stable codes, by field.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "the framework writes it")]
struct Refusal {
    message: String,
    errors: BTreeMap<String, Vec<String>>,
}

/// An answer always has its optional fields and an input may leave them out, so each is described in its own way.
struct Schemas {
    inputs: SchemaGenerator,
    answers: SchemaGenerator,
}

impl Schemas {
    fn new() -> Self {
        let settings = SchemaSettings::draft2020_12().with(|settings| {
            settings.definitions_path = "/components/schemas".into();
        });

        Self {
            inputs: settings.clone().for_deserialize().into_generator(),
            answers: settings.for_serialize().into_generator(),
        }
    }

    fn response(&mut self, description: &str, describe: Describe) -> Value {
        json!({
            "description": description,
            "content": { "application/json": { "schema": describe(&mut self.answers) } },
        })
    }

    fn into_definitions(mut self) -> BTreeMap<String, Value> {
        let mut definitions = BTreeMap::new();
        definitions.extend(self.inputs.take_definitions(true));
        definitions.extend(self.answers.take_definitions(true));

        definitions
    }
}
