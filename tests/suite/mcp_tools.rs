use app::actions::settings;
use app::http::handlers::mcp;
use app::models::{
    AccessScope, Comment, Committee, CommitteeDecision, CommitteeMember, Frequency, Kpi, KpiReading, Note, Objective,
    Person, Task, TaskPriority, User,
};
use laravel::ai;
use laravel::db::{self, Vector, values};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::{Value, json};

use crate::mcp_sign_in::{call, connect, connect_reading, with_connector};
use crate::search::{basis_vec, enable_semantic_search};

/// Claude, signed in as a member.
pub struct Claude<'a> {
    pub app: &'a Application,
    pub token: String,
}

impl<'a> Claude<'a> {
    pub async fn of(app: &'a Application, user: &User) -> laravel::Result<Self> {
        let token = connect(user).await?.access_token;

        Ok(Self { app, token })
    }

    /// The tool's answer, or the code it refused with.
    async fn call(&self, tool: &str, arguments: Value) -> Result<Value, Value> {
        let message = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments},
        });
        let answer = call(self.app, &self.token, message).await;
        answer.assert_ok();
        let result = answer.json()["result"].clone();
        let text = result["content"][0]["text"].as_str().expect("a text answer");
        let value = serde_json::from_str(text).expect("JSON in the text");

        match result["isError"] == json!(true) {
            true => Err(value),
            false => Ok(value),
        }
    }

    pub async fn reads(&self, tool: &str, arguments: Value) -> Value {
        self.call(tool, arguments)
            .await
            .unwrap_or_else(|error| panic!("{tool}: {error}"))
    }

    pub async fn refusal(&self, tool: &str, arguments: Value) -> Value {
        self.call(tool, arguments).await.expect_err(tool)
    }
}

fn titles(list: &Value, name: &str) -> Vec<String> {
    let items = list["items"].as_array().expect("items");

    items
        .iter()
        .map(|item| item[name].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = with_connector)]
async fn mcp_b13_claude_is_told_of_twelve_tools_that_only_read(app: Application) -> laravel::Result<()> {
    let token = connect_reading(&User::factory().create().await?).await?.access_token;
    let hello = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}},
    });
    call(&app, &token, hello)
        .await
        .assert_ok()
        .assert_json_path("result.serverInfo.name", "enan");

    let listed = call(&app, &token, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await;
    let listed = listed.json();
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();

    assert_eq!(
        names,
        [
            "search",
            "home_get",
            "tasks_list",
            "tasks_get",
            "notes_list",
            "notes_get",
            "committees_list",
            "committees_get",
            "kpis_list",
            "kpis_get",
            "people_list",
            "people_get",
        ]
    );
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == json!(true))
    );

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b16_each_record_is_listed_and_read_in_full(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let claude = Claude::of(&app, &user).await?;
    let owner = create!(Person::factory().named("Tariq") {  email: "tariq@office.sa" }).await?;
    let committee = Committee::factory().named("Audit").create().await?;
    create!(CommitteeMember {
        committee_id: committee.id,
        name: "Noura",
        role: app::models::CommitteeMemberRole::Chair
    })
    .await?;
    let note =
        create!(Note::factory().titled("Minutes") {  content: "**Agreed**", committee_id: committee.id }).await?;
    let task = create!(Task::factory().titled("Board pack") {

        owner_id: owner.id,
        committee_id: committee.id,
        source_note_id: note.id,
    })
    .await?;
    create!(Task::factory().titled("Slides") {  parent_id: task.id }).await?;
    create!(Comment {
        entity_type: "task",
        entity_id: task.id,
        created_by: user.id,
        body: "Nearly there"
    })
    .await?;
    let kpi = create!(Kpi::factory().named("Response time") {  frequency: Frequency::Monthly }).await?;
    create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: date(2026, 1, 15),
        value: "42".parse::<Decimal>()?
    })
    .await?;

    let tasks = claude.reads("tasks_list", json!({"view": "all"})).await;
    assert_eq!(titles(&tasks, "title"), ["Board pack"]);
    // Names come beside the ids.
    assert_eq!(tasks["items"][0]["owner"]["id"], json!(owner.id));
    assert_eq!(tasks["items"][0]["committee"]["name"], "Audit");

    let task = claude.reads("tasks_get", json!({"id": task.id})).await;
    assert_eq!(task["subtasks"][0]["title"], "Slides");
    assert_eq!(task["comments"][0]["body"], "Nearly there");
    assert_eq!(task["source_note"]["title"], "Minutes");
    // What only a page needs is left out.
    assert!(task.get("can_edit").is_none() && task.get("activity").is_none());

    assert_eq!(
        titles(&claude.reads("notes_list", json!({})).await, "title"),
        ["Minutes"]
    );
    let note = claude.reads("notes_get", json!({"id": note.id})).await;
    assert_eq!(note["content"], "**Agreed**");
    assert_eq!(note["tasks"][0]["title"], "Board pack");
    assert!(note.get("content_html").is_none());

    assert_eq!(
        titles(&claude.reads("committees_list", json!({})).await, "name"),
        ["Audit"]
    );
    let committee = claude.reads("committees_get", json!({"id": committee.id})).await;
    assert_eq!(committee["members"][0]["name"], "Noura");
    assert_eq!(committee["tasks"][0]["title"], "Board pack");
    assert_eq!(committee["notes"][0]["title"], "Minutes");

    assert_eq!(
        titles(&claude.reads("kpis_list", json!({})).await, "name"),
        ["Response time"]
    );
    let kpi = claude.reads("kpis_get", json!({"id": kpi.id})).await;
    assert_eq!(kpi["readings"][0]["value"], 42.0);

    assert_eq!(
        titles(&claude.reads("people_list", json!({})).await, "full_name"),
        ["Tariq"]
    );
    let person = claude.reads("people_get", json!({"id": owner.id})).await;
    assert_eq!(person["email"], "tariq@office.sa");
    assert_eq!(person["tasks"][0]["title"], "Board pack");

    let found = claude.reads("search", json!({"query": "board"})).await;
    assert_eq!(found["hits"][0]["module"], "tasks");
    let home = claude.reads("home_get", json!({})).await;
    assert_eq!(home["timezone"], "UTC");
    assert_eq!(home["today"], json!(laravel::now().date()));

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b16_lists_filter_and_page_as_the_pages_do(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    let owner = Person::factory().named("Tariq").create().await?;
    create!(Task::factory().titled("Urgent one") {  priority: TaskPriority::Urgent, owner_id: owner.id }).await?;
    Task::factory().count(20).create().await?;
    Kpi::factory().count(51).create().await?;

    let asked = json!({"view": "all", "priority": "urgent", "owner_id": owner.id, "search": "URGENT"});
    assert_eq!(
        titles(&claude.reads("tasks_list", asked).await, "title"),
        ["Urgent one"]
    );

    for (tool, all, last) in [("tasks_list", 21, 1), ("kpis_list", 51, 1)] {
        let view = json!({"view": "all", "page": 2});
        let second = claude.reads(tool, view).await;

        assert_eq!(second["total"], all, "{tool}");
        assert_eq!(
            (&second["page"], &second["last_page"]),
            (&json!(2), &json!(2)),
            "{tool}"
        );
        assert_eq!(second["items"].as_array().unwrap().len(), last, "{tool}");
    }

    let objective = Objective::factory().create().await?;
    create!(Kpi::factory().named("Owned") {  owner_id: owner.id, objective_id: objective.id }).await?;
    for (asked, total) in [
        (json!({"owner_id": owner.id}), 1),
        (json!({"objective_id": objective.id}), 1),
        (json!({"owner_id": "none"}), 51),
        (json!({"owner_id": " none "}), 51),
        (json!({"owner_id": ""}), 52),
        (json!({"objective_id": "none", "owner_id": null}), 51),
    ] {
        assert_eq!(
            claude.reads("kpis_list", asked.clone()).await["total"],
            total,
            "{asked}"
        );
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b16_today_is_the_workspaces_own(app: Application) -> laravel::Result<()> {
    // Fourteen hours ahead of UTC, so from ten in the morning its date is tomorrow's.
    app.travel_to(date(2026, 3, 10).at(12, 0, 0, 0).in_tz("UTC")?);
    settings::write(None, "workspace.timezone", &json!("Pacific/Kiritimati")).await?;

    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    let home = claude.reads("home_get", json!({})).await;
    assert_eq!(home["timezone"], "Pacific/Kiritimati");
    assert_eq!(home["today"], "2026-03-11");

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b16_an_argument_that_makes_no_sense_is_refused_not_ignored(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;

    for (tool, arguments, about) in [
        ("tasks_list", json!({"view": "everything"}), "everything"),
        ("tasks_list", json!({"owner": "Tariq"}), "owner"),
        ("tasks_list", json!({"page": 0}), "page"),
        ("tasks_list", json!({"search": "x".repeat(201)}), "search"),
        ("notes_list", json!({"tag": "x".repeat(51)}), "tag"),
        ("tasks_get", json!({"id": "Board pack"}), "id"),
        ("tasks_get", json!({}), "id"),
        ("search", json!({"query": "board", "limit": 21}), "limit"),
        ("search", json!({"query": " b "}), "query"),
        ("search", json!({}), "query"),
        ("kpis_list", json!({"owner_id": "Tariq"}), "owner_id"),
        ("kpis_list", json!({"objective_id": "Growth"}), "objective_id"),
    ] {
        let refusal = claude.refusal(tool, arguments).await;

        assert_eq!(refusal["code"], "validation", "{tool}");
        assert!(refusal["message"].as_str().unwrap().contains(about), "{refusal}");
    }
    let unknown = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "tasks_delete", "arguments": {}},
    });
    call(&app, &claude.token, unknown)
        .await
        .assert_json_path("error.message", "Unknown tool.");

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b17_a_member_of_their_own_records_reads_no_more_than_on_the_web(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory().named("Member") {  user_id: member.id }).await?;
    let hidden = create!(Task::factory().titled("Hidden") {  created_by: admin.id }).await?;
    let parent = create!(Task::factory().titled("Parent") {

        description: "Secret",
        priority: TaskPriority::Urgent,
        created_by: admin.id,
    })
    .await?;
    create!(Task::factory().titled("Mine") {  parent_id: parent.id, owner_id: person.id, created_by: admin.id })
        .await?;
    create!(Task::factory().titled("Not mine") {  parent_id: parent.id, sort_order: 1, created_by: admin.id }).await?;
    let note = create!(Note::factory().titled("Hidden note") {  created_by: admin.id }).await?;
    let committee = Committee::factory().named("Hidden committee").create().await?;
    let kpi = Kpi::factory().named("Hidden KPI").create().await?;

    let scoped = Claude::of(&app, &member).await?;
    let full = Claude::of(&app, &admin).await?;

    // The parent of a subtask of theirs shows its title and that subtask, and nothing else.
    assert_eq!(
        titles(&scoped.reads("tasks_list", json!({"view": "all"})).await, "title"),
        ["Parent"]
    );
    let shown = scoped.reads("tasks_get", json!({"id": parent.id})).await;
    assert_eq!(shown["subtasks"].as_array().unwrap().len(), 1);
    assert_eq!(shown["subtasks"][0]["title"], "Mine");
    assert_eq!(
        (&shown["description"], &shown["priority"]),
        (&Value::Null, &Value::Null)
    );

    let missing = "0195c1f0-0000-7000-8000-000000000011";
    for (tool, id) in [
        ("tasks_get", hidden.id),
        ("notes_get", note.id),
        ("committees_get", committee.id),
        ("kpis_get", kpi.id),
    ] {
        full.reads(tool, json!({"id": id})).await;
        // A hidden record and one that never was get the same answer.
        let refusal = scoped.refusal(tool, json!({"id": id})).await;
        assert_eq!(refusal["code"], "not_found", "{tool}");
        assert_eq!(refusal, scoped.refusal(tool, json!({"id": missing})).await, "{tool}");
    }
    scoped.refusal("people_get", json!({"id": missing})).await;
    for tool in ["notes_list", "committees_list", "kpis_list"] {
        assert_eq!(scoped.reads(tool, json!({})).await["total"], 0, "{tool}");
        assert_eq!(full.reads(tool, json!({})).await["total"], 1, "{tool}");
    }
    assert_ne!(
        full.reads("search", json!({"query": "hidden"})).await["hits"],
        json!([])
    );
    assert_eq!(
        scoped.reads("search", json!({"query": "hidden"})).await["hits"],
        json!([])
    );

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b15_a_failure_is_reported_and_told_without_its_details(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    db::query!("ALTER TABLE notes RENAME TO notes_gone").statement().await?;

    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "notes_list", "arguments": {}},
    });
    let answer = call(&app, &claude.token, message).await;
    answer.assert_ok().assert_reported::<db::DatabaseError>();
    let result = answer.json()["result"].clone();
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(result["isError"], true);
    assert!(text.contains("unavailable") && !text.contains("notes"), "{text}");

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b02_the_address_answers_only_messages(app: Application) -> laravel::Result<()> {
    app.get(route!(mcp::store)?).await.assert_status(405);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b13_b16_b17_search_supports_hybrid_keyword_semantic_modes_and_enforces_visibility(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = create!(User::factory() {
        access_scope: AccessScope::Own,
    })
    .await?;
    let profile = enable_semantic_search(&admin).await?;

    let now = laravel::time::Timestamp::from(laravel::now());
    let hash = "e".repeat(64);
    let match_vec = Vector::from(basis_vec(0));

    let semantic_task = create!(Task::factory().titled("مراجعة مخصصات الميزانية") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let lexical_task = create!(Task::factory().titled("Financial allocations checklist") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_task = create!(Task::factory().titled("Secret executive allocations") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let trashed_task = create!(Task::factory().titled("Deleted allocations task").trashed() {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_committee = Committee::factory().named("Private Board").create().await?;
    let hidden_decision = create!(CommitteeDecision {
        committee_id: hidden_committee.id,
        reference_code: "PRV-2026-01",
        title: "Confidential allocation cap",
        decision_date: date(2026, 12, 20),
        search_text: "prv-2026-01\nconfidential allocation cap",
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    db::table("task_embeddings")
        .insert([
            values! {
                task_id: semantic_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: semantic_task.revision,
                embedded_at: now,
            },
            values! {
                task_id: hidden_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: hidden_task.revision,
                embedded_at: now,
            },
            values! {
                task_id: trashed_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: trashed_task.revision,
                embedded_at: now,
            },
        ])
        .await?;
    db::table("committee_decision_embeddings")
        .insert(values! {
            committee_decision_id: hidden_decision.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: hidden_decision.revision,
            embedded_at: now,
        })
        .await?;

    let scoped = Claude::of(&app, &member).await?;

    // Schema advertises optional `mode` enum (`hybrid`, `keyword`, `semantic`).
    let listed = call(
        &app,
        &scoped.token,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await
    .json();
    let search_tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "search")
        .expect("search tool");
    assert_eq!(
        search_tool["inputSchema"]["properties"]["mode"]["enum"],
        json!(["hybrid", "keyword", "semantic"])
    );

    // Keep one fake embedding guard alive: `mode: "keyword"` makes zero calls, default `hybrid`
    // consumes the single reply, and `mode: "semantic"` reuses the cached query embedding.
    let embeddings = ai::fake_embeddings().reply([basis_vec(0)]).prevent_stray_embeddings();

    // Explicit `mode: "keyword"` makes zero embedding calls and returns only lexical hits.
    let keyword = scoped
        .reads("search", json!({"query": "financial allocations", "mode": "keyword"}))
        .await;
    let keyword_ids: Vec<&str> = keyword["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hit| hit["id"].as_str())
        .collect();
    assert_eq!(keyword_ids, vec![lexical_task.id.to_string()]);
    embeddings.assert_nothing_generated();

    // Default hybrid mode returns both lexical and semantic matches, and enforces MCP-B17 isolation.
    let hybrid = scoped.reads("search", json!({"query": "financial allocations"})).await;
    let hybrid_ids: Vec<&str> = hybrid["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hit| hit["id"].as_str())
        .collect();
    assert!(hybrid_ids.contains(&lexical_task.id.to_string().as_str()));
    assert!(hybrid_ids.contains(&semantic_task.id.to_string().as_str()));
    assert!(!hybrid_ids.contains(&hidden_task.id.to_string().as_str()));
    assert!(!hybrid_ids.contains(&trashed_task.id.to_string().as_str()));
    assert!(!hybrid_ids.contains(&hidden_decision.id.to_string().as_str()));

    // Explicit `mode: "semantic"` returns only visible semantic hits (cached query, no extra call).
    let semantic = scoped
        .reads("search", json!({"query": "financial allocations", "mode": "semantic"}))
        .await;
    let semantic_ids: Vec<&str> = semantic["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hit| hit["id"].as_str())
        .collect();
    assert_eq!(semantic_ids, vec![semantic_task.id.to_string()]);
    drop(embeddings);

    // Invalid `mode` is refused as `validation`.
    let bad = scoped
        .refusal("search", json!({"query": "financial allocations", "mode": "fuzzy"}))
        .await;
    assert_eq!(bad["code"], "validation");

    Ok(())
}
