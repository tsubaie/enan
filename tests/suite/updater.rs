use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use app::http::handlers::{home, sessions, update_checks, update_statuses, updates};
use app::models::{AuditEntry, User};
use app::services::updater::Updater;
use app::support::updater::{Command, Image, PREVIOUS, Phase, Release, ReleaseNotes, State, Status, Store, recreation};
use laravel::http::client;
use laravel::process::{self, Invocation};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const OLD: &str = "sha256:old";
const NEW: &str = "sha256:new";
const CHANNEL: &str = "ghcr.io/tsubaie/enan:edge";

#[derive(Clone)]
struct Container {
    name: String,
    image: String,
    service: &'static str,
    running: bool,
    address: String,
}

/// A stand-in for Docker: the containers and images of one compose project, and what was asked of it.
#[derive(Default)]
struct World {
    containers: BTreeMap<String, Container>,
    /// What the channel's tag names locally, and what a pull moves it to.
    channel: String,
    registry: String,
    /// The tag the app follows; `CHANNEL` unless a test says otherwise.
    tag: Option<&'static str>,
    /// Whether a container made on the new image answers `/health`.
    new_image_starts: bool,
    backup_fails: bool,
    rename_fails: bool,
    calls: Vec<String>,
}

impl World {
    fn installed() -> Self {
        let container = |name: &str, service: &'static str, address: &str| Container {
            name: name.to_owned(),
            image: OLD.to_owned(),
            service,
            running: true,
            address: address.to_owned(),
        };

        Self {
            containers: BTreeMap::from([
                ("app1".to_owned(), container("enan-app-1", "app", "10.0.0.2")),
                (
                    "updater1".to_owned(),
                    container("enan-updater-1", "updater", "10.0.0.3"),
                ),
            ]),
            channel: OLD.to_owned(),
            registry: OLD.to_owned(),
            new_image_starts: true,
            ..Self::default()
        }
    }

    fn tag(&self) -> &'static str {
        self.tag.unwrap_or(CHANNEL)
    }

    fn id_of(&self, name_or_id: &str) -> Option<String> {
        self.containers
            .iter()
            .find(|(id, container)| *id == name_or_id || container.name == name_or_id)
            .map(|(id, _)| id.clone())
    }

    fn inspect(&self, id: &str) -> Value {
        let container = &self.containers[id];

        json!({
            "Id": id,
            "Name": format!("/{}", container.name),
            "Image": container.image,
            "State": { "Running": container.running },
            "Config": {
                "Image": self.tag(),
                "Hostname": id,
                "Env": ["APP_URL=https://office.example", "SERVER_PORT=8000"],
                "Cmd": ["sh", "-c", "serve"],
                "Labels": {
                    "com.docker.compose.project": "enan",
                    "com.docker.compose.service": container.service,
                    "com.docker.compose.image": container.image,
                    "org.opencontainers.image.revision": revision_of(&container.image),
                },
            },
            "HostConfig": { "RestartPolicy": { "Name": "unless-stopped" } },
            "NetworkSettings": { "Networks": { "enan_default": {
                "IPAddress": container.address,
                "Aliases": [container.service, id],
            } } },
        })
    }

    fn answer(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let ok = |value: Value| (200, value.to_string());
        let missing = (404, json!({ "message": "no such thing" }).to_string());

        self.calls.push(format!("{method} {path}"));

        match (method, parts.as_slice()) {
            ("GET", ["containers", "json"]) => ok(self
                .containers
                .iter()
                .filter(|(_, container)| query.ends_with(&listing(container.service)))
                .map(|(id, container)| json!({ "Id": id, "Names": [format!("/{}", container.name)] }))
                .collect()),
            ("GET", ["containers", name, "json"]) => match self.id_of(name) {
                Some(id) => ok(self.inspect(&id)),
                None => missing,
            },
            ("GET", ["containers", _, "logs"]) => (200, "the new app said why it stopped".to_owned()),
            ("GET", ["images", name @ .., "json"]) => {
                let name = name.join("/");
                let id = if name == self.tag() { self.channel.clone() } else { name };

                ok(json!({ "Id": id, "Config": {
                    "Cmd": ["sh", "-c", "serve"],
                    "Env": ["SERVER_PORT=8000"],
                    "Labels": {
                        "org.opencontainers.image.version": if id == OLD { "2026.12.1" } else { "2026.12.3" },
                        "org.opencontainers.image.revision": revision_of(&id),
                    },
                } }))
            }
            ("POST", ["images", "create"]) => {
                self.channel = self.registry.clone();
                ok(json!({ "status": "up to date" }))
            }
            ("POST", ["containers", _, "exec"]) => ok(json!({ "Id": "exec1" })),
            ("POST", ["exec", _, "start"]) => (200, "\u{1}\u{0}{\"id\":\"backup-1\"}\n".to_owned()),
            ("GET", ["exec", _, "json"]) => ok(json!({ "ExitCode": i32::from(self.backup_fails) })),
            ("POST", ["containers", "create"]) => {
                let name = query.trim_start_matches("name=").to_owned();
                let service = ["updater", "voice-worker"]
                    .into_iter()
                    .find(|service| name.contains(service))
                    .unwrap_or("app");
                let id = format!("{service}2");

                assert_eq!(body.as_ref().map(|body| &body["Image"]), Some(&json!(CHANNEL)));
                self.containers.insert(
                    id.clone(),
                    Container {
                        name,
                        image: self.channel.clone(),
                        service,
                        running: false,
                        address: "10.0.0.9".to_owned(),
                    },
                );
                ok(json!({ "Id": id }))
            }
            ("POST", ["containers", id, action]) => {
                let Some(id) = self.id_of(id) else { return missing };
                let container = self.containers.get_mut(&id).expect("the container");

                match *action {
                    "stop" => {
                        if !container.running {
                            return (304, String::new());
                        }
                        container.running = false;
                    }
                    "start" => {
                        if container.running {
                            return (304, String::new());
                        }
                        container.running = true;
                    }
                    "rename" => {
                        if self.rename_fails {
                            return (500, json!({ "message": "rename failed" }).to_string());
                        }
                        container.name = query.trim_start_matches("name=").to_owned();
                    }
                    _ => return missing,
                }
                (204, String::new())
            }
            ("DELETE", ["containers", id]) => match self.id_of(id) {
                Some(id) => {
                    self.containers.remove(&id);
                    (204, String::new())
                }
                None => missing,
            },
            _ => missing,
        }
    }

    fn health(&self, address: &str) -> Option<Value> {
        let container = self
            .containers
            .values()
            .find(|container| container.address == address)?;
        let starts = container.image == OLD || self.new_image_starts;

        (container.running && starts).then(|| json!({ "db": true, "revision": revision_of(&container.image) }))
    }
}

/// How the query of a container list ends for a service: `…service%3D<name>%22%5D%7D`.
fn listing(service: &str) -> String {
    format!("service%3D{service}%22%5D%7D")
}

fn revision_of(image: &str) -> String {
    let digit = if image == OLD { "a" } else { "b" };
    digit.repeat(40)
}

/// Answers every `curl` the updater runs from the world, and gives the updater a folder of its own.
fn started(name: &str, world: &Arc<Mutex<World>>) -> (Updater, process::ProcessFake) {
    let docker = Arc::clone(world);
    let fake = process::fake().with("curl *", move |curl: &Invocation| {
        let arguments: Vec<String> = curl
            .arguments()
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        let url = arguments
            .iter()
            .find(|argument| argument.starts_with("http://"))
            .expect("a URL");
        let mut world = docker.lock().expect("the world");

        match url.strip_prefix("http://docker") {
            Some(path) => {
                let method = &arguments[arguments.iter().position(|argument| argument == "-X").expect("-X") + 1];
                let body = arguments
                    .iter()
                    .position(|argument| argument == "--data-binary")
                    .map(|at| {
                        assert_eq!(
                            arguments[at + 1],
                            "@-",
                            "request bodies must be passed via stdin, not argv"
                        );
                        serde_json::from_slice(curl.input().expect("stdin payload")).expect("valid JSON body")
                    });
                let (code, text) = world.answer(method, path, body);

                process::result().output(format!("{text}\n{code}"))
            }
            None => {
                let address = url.trim_start_matches("http://").split(':').next().unwrap_or_default();

                match world.health(address) {
                    Some(health) => process::result().output(health.to_string()),
                    None => process::result().error_output("connection refused").exit_code(7),
                }
            }
        }
    });
    let dir: PathBuf = std::env::temp_dir().join(format!("enan-updater-test-{}-{name}", std::process::id()));
    let state_dir: PathBuf =
        std::env::temp_dir().join(format!("enan-updater-test-{}-{name}-state", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&state_dir);

    (
        Updater {
            store: Store { dir },
            state_store: Store { dir: state_dir },
            socket: "/var/run/docker.sock".to_owned(),
            service: "app".to_owned(),
            interval: 86_400,
            health_timeout: 0,
            stop_timeout: 35,
            pause: 1,
            own: "updater1".to_owned(),
        },
        fake,
    )
}

fn world_with_release() -> Arc<Mutex<World>> {
    let mut world = World::installed();
    world.registry = NEW.to_owned();

    Arc::new(Mutex::new(world))
}

#[test]
fn admin_b56_a_container_is_made_again_without_what_its_image_gave_it() {
    let world = World::installed();
    let old_image = json!({ "Id": OLD, "Config": {
        "Cmd": ["sh", "-c", "serve"],
        "Env": ["SERVER_PORT=8000"],
        "Labels": { "org.opencontainers.image.revision": revision_of(OLD) },
    } });
    let new_image = Image {
        id: NEW.to_owned(),
        ..Image::default()
    };

    let mut old = world.inspect("app1");
    let id = "4f2a9c1e7b3d".to_owned() + &"0".repeat(52);
    old["Id"] = json!(id);
    old["Config"]["Hostname"] = json!(id[..12]);
    old["NetworkSettings"]["Networks"]["enan_default"]["Aliases"] = json!(["app", id[..12]]);

    let body = recreation(&old, &old_image, &new_image);

    // The image's own command, environment and labels are left to the new image...
    assert_eq!(body.get("Cmd"), None);
    assert_eq!(body["Env"], json!(["APP_URL=https://office.example"]));
    assert_eq!(body["Labels"].get("org.opencontainers.image.revision"), None);
    // ...and what compose gave the container is kept, with the image compose will find there.
    assert_eq!(body["Image"], json!(CHANNEL));
    assert_eq!(body["Labels"]["com.docker.compose.service"], json!("app"));
    assert_eq!(body["Labels"]["com.docker.compose.image"], json!(NEW));
    assert_eq!(body["HostConfig"]["RestartPolicy"]["Name"], json!("unless-stopped"));
    // Docker's own additions (the id as host name and alias) are not carried over.
    assert_eq!(body.get("Hostname"), None);
    assert_eq!(
        body["NetworkingConfig"]["EndpointsConfig"]["enan_default"]["Aliases"],
        json!(["app"])
    );
}

#[laravel::test]
async fn admin_b57_a_request_reaches_the_updater_once(_app: Application) {
    let store = Store {
        dir: std::env::temp_dir().join(format!("enan-updater-test-{}-commands", std::process::id())),
    };
    let _ = std::fs::remove_dir_all(&store.dir);

    store.ask(&Command::Check).expect("a request");
    store.ask(&Command::Install { id: NEW.to_owned() }).expect("a request");

    assert_eq!(
        store.take_commands(),
        vec![Command::Check, Command::Install { id: NEW.to_owned() }]
    );
    assert_eq!(store.take_commands(), vec![]);
}

#[laravel::test]
async fn admin_b56_a_check_announces_a_new_image_and_nothing_else(_app: Application) -> laravel::Result<()> {
    let world = Arc::new(Mutex::new(World::installed()));
    let _github = client::fake();
    let (updater, _docker) = started("check", &world);

    updater.check().await?;
    let status = updater.store.status().expect("a status");
    assert_eq!(status.state, "checked");
    assert_eq!(status.candidate, None);
    assert_eq!(status.running.map(|image| image.id), Some(OLD.to_owned()));

    world.lock().expect("the world").registry = NEW.to_owned();
    updater.check().await?;
    let status = updater.store.status().expect("a status");
    assert_eq!(status.state, "available");
    assert_eq!(
        status.candidate,
        Some(Image {
            id: NEW.to_owned(),
            version: Some("2026.12.3".to_owned()),
            revision: Some(revision_of(NEW)),
            source: None,
        })
    );
    // Announcing changes nothing that runs.
    assert_eq!(world.lock().expect("the world").containers["app1"].image, OLD);

    Ok(())
}

#[laravel::test]
async fn admin_b56_an_install_backs_up_swaps_and_verifies(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("install", &world);

    updater.check().await?;
    let replaced = updater.install(NEW).await?;

    let status = updater.store.status().expect("a status");
    assert_eq!(status.state, "updated");
    assert_eq!(status.running.map(|image| image.id), Some(NEW.to_owned()));
    assert_eq!(status.candidate, None);
    assert_eq!(status.backup.as_deref(), Some("backup-1"));
    assert_eq!(updater.store.state().phase, Phase::Idle);

    let world = world.lock().expect("the world");
    // The old container is gone and the new one has its name.
    assert_eq!(world.containers.get("app1").map(|container| &container.name), None);
    assert_eq!(world.containers["app2"].name, "enan-app-1");
    assert!(world.containers["app2"].running);
    // The backup comes before anything is stopped.
    let at = |call: &str| world.calls.iter().position(|made| made == call).expect(call);
    assert!(at("POST /exec/exec1/start") < at("POST /containers/app1/stop"));
    // The updater ran the old image too, so a new one was started to replace it.
    assert!(replaced);
    assert_eq!(world.containers["updater2"].name, "enan-updater-1-enan-next");

    Ok(())
}

fn add_worker(world: &Arc<Mutex<World>>) {
    world.lock().expect("the world").containers.insert(
        "worker1".to_owned(),
        Container {
            name: "enan-voice-worker-1".to_owned(),
            image: OLD.to_owned(),
            service: "voice-worker",
            running: true,
            address: "10.0.0.4".to_owned(),
        },
    );
}

#[laravel::test]
async fn admin_b56_an_install_moves_the_voice_worker_too(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    add_worker(&world);
    let _github = client::fake();
    let (updater, _docker) = started("worker", &world);

    updater.check().await?;
    updater.install(NEW).await?;

    let world = world.lock().expect("the world");
    let worker = &world.containers["voice-worker2"];
    assert_eq!(worker.name, "enan-voice-worker-1");
    assert_eq!(worker.image, NEW);
    assert!(worker.running);
    assert!(!world.containers.contains_key("worker1"));

    Ok(())
}

#[laravel::test]
async fn admin_b56_a_rolled_back_update_leaves_the_voice_worker(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    add_worker(&world);
    world.lock().expect("the world").new_image_starts = false;
    let _github = client::fake();
    let (updater, _docker) = started("worker-rollback", &world);

    updater.check().await?;
    updater.install(NEW).await?;

    let world = world.lock().expect("the world");
    assert_eq!(world.containers["worker1"].image, OLD);
    assert!(world.containers["worker1"].running);

    Ok(())
}

#[laravel::test]
async fn admin_b56_a_worker_left_behind_catches_up(_app: Application) -> laravel::Result<()> {
    let world = Arc::new(Mutex::new(World::installed()));
    add_worker(&world);
    {
        // The app was moved by an updater that did not know the worker.
        let mut world = world.lock().expect("the world");
        world.containers.get_mut("app1").expect("the app").image = NEW.to_owned();
        world.channel = NEW.to_owned();
    }
    let (updater, _docker) = started("worker-behind", &world);

    updater.move_workers().await?;
    updater.move_workers().await?;

    let world = world.lock().expect("the world");
    assert_eq!(world.containers["voice-worker2"].image, NEW);
    assert_eq!(world.containers["voice-worker2"].name, "enan-voice-worker-1");
    assert!(world.containers["voice-worker2"].running);
    // Once it has caught up, it is not made again.
    let created = world
        .calls
        .iter()
        .filter(|call| *call == "POST /containers/create")
        .count();
    assert_eq!(created, 1);

    Ok(())
}

#[laravel::test]
async fn admin_b56_an_image_that_does_not_come_up_is_rolled_back(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    world.lock().expect("the world").new_image_starts = false;
    let _github = client::fake();
    let (updater, _docker) = started("rollback", &world);

    updater.check().await?;
    let replaced = updater.install(NEW).await?;

    let status = updater.store.status().expect("a status");
    assert_eq!(status.state, "rolled_back");
    assert_eq!(status.step.as_deref(), Some("verify"));
    assert!(status.error.unwrap_or_default().contains("not healthy"));
    assert_eq!(status.log.as_deref(), Some("the new app said why it stopped"));
    assert_eq!(status.backup.as_deref(), Some("backup-1"));
    assert_eq!(status.running.map(|image| image.id), Some(OLD.to_owned()));
    assert!(!replaced);

    let world = world.lock().expect("the world");
    // The previous container is back under its name and running; the new one is gone.
    assert_eq!(world.containers["app1"].name, "enan-app-1");
    assert!(world.containers["app1"].running);
    assert!(!world.containers.contains_key("app2"));
    assert!(!world.containers.contains_key("updater2"));

    Ok(())
}

#[laravel::test]
async fn admin_b56_a_failed_backup_leaves_the_app_running(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    world.lock().expect("the world").backup_fails = true;
    let _github = client::fake();
    let (updater, _docker) = started("backup", &world);

    updater.check().await?;
    updater.install(NEW).await?;

    let status = updater.store.status().expect("a status");
    assert_eq!(status.state, "rolled_back");
    assert_eq!(status.step.as_deref(), Some("backup"));

    let world = world.lock().expect("the world");
    assert!(world.containers["app1"].running);
    assert!(!world.calls.iter().any(|call| call.ends_with("/stop")));

    Ok(())
}

#[laravel::test]
async fn admin_b56_only_the_announced_image_is_installed(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("stale", &world);

    updater.check().await?;
    updater.install("sha256:something-else").await?;

    assert_eq!(updater.store.status().expect("a status").state, "available");
    assert!(world.lock().expect("the world").containers["app1"].running);

    Ok(())
}

#[laravel::test]
async fn admin_b56_an_interrupted_update_is_finished_or_reversed(_app: Application) -> laravel::Result<()> {
    let interrupted = |world: &Arc<Mutex<World>>, phase: Phase| {
        let mut world = world.lock().expect("the world");
        let app = world.containers.get_mut("app1").expect("the app");

        app.running = false;
        app.name = format!("enan-app-1{PREVIOUS}");

        State {
            phase,
            target: Some(Image {
                id: NEW.to_owned(),
                version: None,
                revision: Some(revision_of(NEW)),
                source: None,
            }),
            previous: Some(Image {
                id: OLD.to_owned(),
                ..Image::default()
            }),
            previous_container: Some("app1".to_owned()),
            name: Some("enan-app-1".to_owned()),
            backup: Some("backup-1".to_owned()),
        }
    };

    // Stopped after the old container was set aside and before a new one was made: put it back.
    let world = world_with_release();
    let _github = client::fake();
    let (updater, docker) = started("recover-switching", &world);
    updater
        .state_store
        .write("state.json", &interrupted(&world, Phase::Switching))?;
    updater.recover().await?;
    assert_eq!(updater.store.status().expect("a status").state, "rolled_back");
    assert_eq!(world.lock().expect("the world").containers["app1"].name, "enan-app-1");
    assert!(world.lock().expect("the world").containers["app1"].running);
    drop(docker);

    // Stopped while the new container was being checked, and it is healthy: finish.
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("recover-verifying", &world);
    updater
        .state_store
        .write("state.json", &interrupted(&world, Phase::Verifying))?;
    {
        let mut world = world.lock().expect("the world");
        world.channel = NEW.to_owned();
        world.containers.insert(
            "app2".to_owned(),
            Container {
                name: "enan-app-1".to_owned(),
                image: NEW.to_owned(),
                service: "app",
                running: true,
                address: "10.0.0.9".to_owned(),
            },
        );
    }
    updater.recover().await?;
    assert_eq!(updater.store.status().expect("a status").state, "updated");
    assert!(!world.lock().expect("the world").containers.contains_key("app1"));

    Ok(())
}

fn shared_folder() -> PathBuf {
    std::env::temp_dir().join(format!("enan-updater-test-{}-shared", std::process::id()))
}

fn app_with_an_updater() -> Application {
    app::testing::configure()
        .with_env("ENAN_UPDATER_DIR", shared_folder().to_string_lossy())
        .create()
}

#[laravel::test(app = app_with_an_updater)]
async fn admin_b57_admin_b77_administration_asks_and_the_updater_answers(app: Application) -> laravel::Result<()> {
    let store = Store { dir: shared_folder() };
    let _ = std::fs::remove_dir_all(&store.dir);
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    // Guests are redirected to sign in on every updater route.
    for guest_response in [
        app.get(route!(updates::index)?).await,
        app.post(route!(update_checks::store)?).from("/").await,
        app.post(route!(updates::store)?)
            .from("/")
            .form(json!({ "id": NEW }))
            .await,
        app.get(route!(update_statuses::show)?).await,
    ] {
        guest_response.assert_redirect_to(route!(sessions::create)?);
    }

    // No updater has written a status: the page says so.
    app.get(route!(updates::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Updates")
        .equals("update", Value::Null)
        .equals("user.update_available", false);

    store.write(
        "status.json",
        &Status {
            state: "available".to_owned(),
            candidate: Some(Image {
                id: NEW.to_owned(),
                ..Image::default()
            }),
            ..Status::default()
        },
    )?;

    // ADMIN-B58: an administrator is told a release waits; a member is not, and may not ask.
    app.get(route!(updates::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("update.state", "available")
        .equals("user.update_available", true);
    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("user.update_available", false);
    for refused in [
        app.post(route!(update_checks::store)?)
            .from("/")
            .acting_as(&member)
            .await,
        app.post(route!(updates::store)?)
            .from("/")
            .acting_as(&member)
            .form(json!({ "id": NEW }))
            .await,
        app.get(route!(update_statuses::show)?).acting_as(&member).await,
    ] {
        refused.assert_status(403);
    }
    assert_eq!(store.take_commands(), vec![]);

    app.post(route!(update_checks::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(updates::store)?)
        .from("/")
        .acting_as(&admin)
        .form(json!({ "id": NEW }))
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(updates::store)?)
        .from("/")
        .acting_as(&admin)
        .form(json!({}))
        .await
        .assert_redirect_back_with_errors(&["id"]);

    app.get(route!(updates::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("history.0.event", "requested")
        .equals("history.0.image.id", NEW)
        .equals("history.0.actor", admin.name.clone());

    assert_eq!(
        store.take_commands(),
        vec![Command::Check, Command::Install { id: NEW.to_owned() }]
    );
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.like("updater.%"))
            .count()
            .await?,
        2
    );

    // ADMIN-B59: the page follows an update through the status alone.
    app.get(route!(update_statuses::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("state", "available");

    Ok(())
}

#[laravel::test]
async fn admin_b56_recover_rejects_invalid_container_identifiers_in_state(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("invalid-state", &world);

    updater.state_store.write(
        "state.json",
        &State {
            phase: Phase::Switching,
            target: Some(Image {
                id: NEW.to_owned(),
                ..Image::default()
            }),
            previous: Some(Image {
                id: OLD.to_owned(),
                ..Image::default()
            }),
            previous_container: Some("../../images/prune".to_owned()),
            name: Some("enan-app-1".to_owned()),
            backup: None,
        },
    )?;

    assert!(updater.recover().await.is_err());
    assert!(world.lock().expect("the world").calls.is_empty());

    Ok(())
}

#[laravel::test]
async fn admin_b56_stop_and_start_treat_304_not_modified_as_success(_app: Application) -> laravel::Result<()> {
    // App is already stopped before install starts: Docker answers 304 to /stop, and install still succeeds.
    let world = world_with_release();
    world
        .lock()
        .expect("the world")
        .containers
        .get_mut("app1")
        .expect("app")
        .running = false;
    let _github = client::fake();
    let (updater, docker) = started("stop-304", &world);

    updater.check().await?;
    updater.install(NEW).await?;
    assert_eq!(updater.store.status().expect("status").state, "updated");
    drop(docker);

    // Rollback when the previous container was never stopped: Docker answers 304 to /start, and rollback still succeeds.
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("start-304", &world);
    updater.state_store.write(
        "state.json",
        &State {
            phase: Phase::Switching,
            target: Some(Image {
                id: NEW.to_owned(),
                ..Image::default()
            }),
            previous: Some(Image {
                id: OLD.to_owned(),
                ..Image::default()
            }),
            previous_container: Some("app1".to_owned()),
            name: Some("enan-app-1".to_owned()),
            backup: None,
        },
    )?;

    updater.recover().await?;
    assert_eq!(updater.store.status().expect("status").state, "rolled_back");
    assert_eq!(updater.state_store.state().phase, Phase::Idle);

    Ok(())
}

#[laravel::test]
async fn admin_b56_rollback_rename_failure_marks_rollback_failed_and_keeps_state(
    _app: Application,
) -> laravel::Result<()> {
    let world = world_with_release();
    {
        let mut world = world.lock().expect("the world");
        let app = world.containers.get_mut("app1").expect("app");
        app.running = false;
        app.name = format!("enan-app-1{PREVIOUS}");
        world.rename_fails = true;
    }
    let _github = client::fake();
    let (updater, _docker) = started("rename-fail", &world);

    updater.state_store.write(
        "state.json",
        &State {
            phase: Phase::Switching,
            target: Some(Image {
                id: NEW.to_owned(),
                ..Image::default()
            }),
            previous: Some(Image {
                id: OLD.to_owned(),
                ..Image::default()
            }),
            previous_container: Some("app1".to_owned()),
            name: Some("enan-app-1".to_owned()),
            backup: None,
        },
    )?;

    updater.recover().await?;
    assert_eq!(updater.store.status().expect("status").state, "rollback_failed");
    assert_eq!(updater.state_store.state().phase, Phase::Switching);

    Ok(())
}

#[laravel::test]
async fn admin_b77_results_survive_later_checks_without_repeating(_app: Application) -> laravel::Result<()> {
    let world = world_with_release();
    let _github = client::fake();
    let (updater, _docker) = started("history", &world);
    updater.check().await?;
    assert!(updater.store.history().is_empty());
    updater.install(NEW).await?;
    updater.check().await?;
    updater.check().await?;
    let events = updater.store.history();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "updated");
    assert_eq!(events[0].image.as_ref().unwrap().id, NEW);
    Ok(())
}

const STABLE: &str = "ghcr.io/tsubaie/enan:latest";
const RELEASES: &str = "api.github.com/repos/tsubaie/enan/releases*";

fn following(tag: &'static str) -> Arc<Mutex<World>> {
    let world = world_with_release();
    world.lock().expect("the world").tag = Some(tag);
    world
}

fn notes(updater: &Updater) -> ReleaseNotes {
    updater
        .store
        .status()
        .expect("a status")
        .release_notes
        .expect("release notes")
}

fn release(tag: &str, body: &str) -> Value {
    json!({ "tag_name": tag, "body": body, "published_at": "2026-12-20T10:00:00Z" })
}

#[laravel::test]
async fn admin_b79_a_release_channel_reads_every_release_since_the_running_one(
    _app: Application,
) -> laravel::Result<()> {
    let github = client::fake().with(
        RELEASES,
        json!([
            release("v2026.12.4", "not yet ours"),
            release("v2026.12.2", "two"),
            release("v2026.12.3", "three"),
            release("v2026.12.1", "already running"),
        ]),
    );
    let (updater, _docker) = started("notes-releases", &following(STABLE));

    updater.check().await?;
    updater.check().await?;

    let notes = notes(&updater);
    let versions: Vec<&str> = notes.releases.iter().map(|release| release.version.as_str()).collect();
    assert_eq!(versions, ["2026.12.3", "2026.12.2"]);
    assert_eq!(notes.releases[0].body, "three");
    assert!(notes.commits.is_empty());
    // The second check found the same images, so GitHub was asked once.
    github.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn admin_b79_edge_reads_commits_even_when_a_release_has_its_version(_app: Application) -> laravel::Result<()> {
    let github = client::fake().with(
        "api.github.com/repos/tsubaie/enan/compare/*",
        json!({ "total_commits": 2, "commits": [
            { "commit": { "message": "fix: older\n\nwhy" } },
            { "commit": { "message": "feat: newer" } },
        ] }),
    );
    let (updater, _docker) = started("notes-edge", &following(CHANNEL));

    updater.check().await?;

    let notes = notes(&updater);
    assert_eq!(notes.commits, ["feat: newer", "fix: older"]);
    assert!(notes.releases.is_empty());
    assert!(
        notes
            .url
            .ends_with(&format!("/compare/{}...{}", revision_of(OLD), revision_of(NEW)))
    );
    github.assert_sent_count(1);
    // GitHub refuses a request that does not say who asks.
    github.assert_sent(|request| request.has_header("user-agent", "enan-updater"));

    Ok(())
}

#[laravel::test]
async fn admin_b79_missing_notes_never_fail_a_check_and_are_asked_for_again(_app: Application) -> laravel::Result<()> {
    let github = client::fake().with(
        RELEASES,
        client::sequence()
            .push(client::failed_connection())
            .push(403)
            // The image is tagged before its release is made.
            .push(json!([release("v2026.12.2", "two")]))
            .push(json!([release("v2026.12.3", "three")])),
    );
    let (updater, _docker) = started("notes-retry", &following(STABLE));

    for _ in 0..3 {
        updater.check().await?;
        let status = updater.store.status().expect("a status");
        assert_eq!(status.state, "available");
        assert_eq!(status.error, None);
        assert!(notes(&updater).is_empty());
    }
    updater.check().await?;

    assert_eq!(notes(&updater).releases.len(), 1);
    github.assert_sent_count(4);

    Ok(())
}

#[laravel::test(app = app_showing_notes)]
async fn admin_b79_the_page_gets_safe_html_for_the_announced_image_only(app: Application) -> laravel::Result<()> {
    let store = Store { dir: notes_folder() };
    let _ = std::fs::remove_dir_all(&store.dir);
    let admin = User::factory().admin().create().await?;
    let image = |id: &str| Image {
        id: id.to_owned(),
        ..Image::default()
    };
    let mut status = Status {
        state: "available".to_owned(),
        running: Some(image(OLD)),
        candidate: Some(image(NEW)),
        release_notes: Some(ReleaseNotes {
            running: OLD.to_owned(),
            candidate: NEW.to_owned(),
            releases: vec![Release {
                version: "2026.12.3".to_owned(),
                published_at: None,
                body: "**New** <script>alert(1)</script> ![x](https://example.com/x.png)".to_owned(),
                html: None,
            }],
            ..ReleaseNotes::default()
        }),
        ..Status::default()
    };
    store.write("status.json", &status)?;

    let shown: Value = app.get(route!(update_statuses::show)?).acting_as(&admin).await.json();
    let release = &shown["release_notes"]["releases"][0];
    let html = release["html"].as_str().expect("html");
    assert!(html.contains(">New</strong>"), "{html}");
    assert!(!html.contains("<script") && !html.contains("<img"), "{html}");
    assert_eq!(release.get("body"), None);

    app.get(route!(updates::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("update.release_notes.releases.0.html", html);

    status.candidate = Some(image("sha256:newer"));
    store.write("status.json", &status)?;
    let shown: Value = app.get(route!(update_statuses::show)?).acting_as(&admin).await.json();
    assert_eq!(shown.get("release_notes"), None);

    Ok(())
}

fn notes_folder() -> PathBuf {
    std::env::temp_dir().join(format!("enan-updater-test-{}-notes", std::process::id()))
}

fn app_showing_notes() -> Application {
    app::testing::configure()
        .with_env("ENAN_UPDATER_DIR", notes_folder().to_string_lossy())
        .create()
}

#[laravel::test]
async fn admin_b79_release_notes_stop_at_ten_releases_and_50_kb(_app: Application) -> laravel::Result<()> {
    // One byte, then two-byte letters: the limit falls inside a letter.
    let long = format!("a{}", "ع".repeat(30_000));
    let mut found: Vec<Value> = (1..=10)
        .map(|patch| release(&format!("v2026.12.2.{patch}"), "older"))
        .collect();
    found.push(release("v2026.12.3", &long));
    let _github = client::fake().with(RELEASES, Value::Array(found));
    let (updater, _docker) = started("notes-limits", &following(STABLE));

    updater.check().await?;

    let notes = notes(&updater);
    assert!(notes.truncated);
    assert_eq!(notes.releases.len(), 10);
    assert_eq!(notes.releases[0].body.len(), 50 * 1024 - 1);
    let kept: usize = notes.releases.iter().map(|release| release.body.len()).sum();
    assert_eq!(kept, 50 * 1024);

    Ok(())
}

#[laravel::test]
async fn admin_b79_edge_stops_at_25_commits(_app: Application) -> laravel::Result<()> {
    let commits: Vec<Value> = (1..=26)
        .map(|number| json!({ "commit": { "message": format!("commit {number}") } }))
        .collect();
    let _github = client::fake().with(
        "api.github.com/repos/tsubaie/enan/compare/*",
        json!({ "total_commits": 26, "commits": commits }),
    );
    let (updater, _docker) = started("notes-many-commits", &following(CHANNEL));

    updater.check().await?;

    let notes = notes(&updater);
    assert!(notes.truncated);
    assert_eq!(notes.commits.len(), 25);
    assert_eq!(notes.commits.first().map(String::as_str), Some("commit 26"));
    assert_eq!(notes.commits.last().map(String::as_str), Some("commit 2"));

    Ok(())
}

#[laravel::test]
async fn admin_b79_check_now_reads_rewritten_notes_and_keeps_them_when_it_cannot(
    _app: Application,
) -> laravel::Result<()> {
    let _github = client::fake().with(
        RELEASES,
        client::sequence()
            .push(json!([release("v2026.12.3", "generated")]))
            .push(json!([release("v2026.12.3", "rewritten")]))
            .push(503),
    );
    let (updater, _docker) = started("notes-again", &following(STABLE));

    updater.check().await?;
    updater.check_now().await?;
    assert_eq!(notes(&updater).releases[0].body, "rewritten");
    updater.check_now().await?;
    assert_eq!(notes(&updater).releases[0].body, "rewritten");

    Ok(())
}
