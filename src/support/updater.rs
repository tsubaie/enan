//! ADMIN-B56: what the updater remembers and reports, and how a container is made again on a new
//! image. Nothing here talks to Docker; `actions::updater` does.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// An app image, by what Docker and its labels say about it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// The repository the image was built from, as its label says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Image {
    /// From Docker's `GET /images/{name}/json`.
    pub fn of(inspected: &Value) -> Self {
        let label = |name: &str| {
            inspected["Config"]["Labels"][name]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };

        Self {
            id: inspected["Id"].as_str().unwrap_or_default().to_owned(),
            version: label("org.opencontainers.image.version"),
            revision: label("org.opencontainers.image.revision"),
            source: label("org.opencontainers.image.source"),
        }
    }
}

/// ADMIN-B79: what changed between the running image and the announced one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseNotes {
    /// The images compared, so notes are never shown for another pair.
    pub running: String,
    pub candidate: String,
    /// Where to read the changes on GitHub.
    pub url: String,
    /// Official releases, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<Release>,
    /// `edge`: the titles of the new commits, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<String>,
    #[serde(default)]
    pub truncated: bool,
}

impl ReleaseNotes {
    pub fn is_empty(&self) -> bool {
        self.releases.is_empty() && self.commits.is_empty()
    }

    pub fn is_about(&self, running: &Image, candidate: &Image) -> bool {
        self.running == running.id && self.candidate == candidate.id
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub published_at: Option<Timestamp>,
    /// Markdown, as GitHub has it. The app renders it; the file never holds HTML.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
}

/// Where an update stands. Anything but idle at start means the updater stopped during an update,
/// and recovery finishes or reverses it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    /// The previous container is stopped and renamed, or about to be.
    Switching,
    /// The new container exists and is being checked.
    Verifying,
}

/// The updater's own memory (`state.json`), written before every step that changes Docker.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    pub target: Option<Image>,
    pub previous: Option<Image>,
    /// The container the update replaces, renamed to `name` + `PREVIOUS` until the new one is verified.
    pub previous_container: Option<String>,
    pub name: Option<String>,
    pub backup: Option<String>,
}

pub const PREVIOUS: &str = "-enan-previous";
/// A new updater, started by the one it replaces, carries this suffix until it has taken over.
pub const NEXT: &str = "-enan-next";

/// What an administrator reads (`status.json`). It holds no secrets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// `checking`, `checked`, `available`, `updating`, `updated`, `rolled_back` or `rollback_failed`.
    pub state: String,
    /// While updating, or where a failed update stopped: `download`, `backup`, `switch` or `verify`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    pub running: Option<Image>,
    pub candidate: Option<Image>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<ReleaseNotes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The backup taken before the last update, and how to restore it by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_command: Option<String>,
    /// The new container's last lines, when it was rolled back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub last_check_at: Option<Timestamp>,
    /// How often the updater checks, so a reader can tell when it has stopped.
    pub interval_seconds: u64,
}

/// ADMIN-B77: keep the outcome independently of status.json. Container logs and restore
/// commands belong to the live status only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateEvent {
    pub at: Timestamp,
    pub event: String,
    pub image: Option<Image>,
    pub actor: Option<String>,
}

impl Status {
    fn outcome(&self) -> Option<UpdateEvent> {
        let (event, image) = match self.state.as_str() {
            "updated" => ("updated", &self.running),
            "rolled_back" if self.step.as_deref() == Some("backup") => ("backup_failed", &self.candidate),
            "rolled_back" => ("rolled_back", &self.candidate),
            "rollback_failed" => ("rollback_failed", &self.candidate),
            _ => return None,
        };

        Some(UpdateEvent {
            at: self.finished_at?,
            event: event.to_owned(),
            image: image.clone(),
            actor: None,
        })
    }
}

/// What Administration asks of the updater: a file in the commands folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Check,
    /// Install the announced image; `id` is the one the administrator saw.
    Install {
        id: String,
    },
}

/// The folder the app and the updater share: `status.json`, `state.json` and `commands/`.
#[derive(Debug, Clone)]
pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn status(&self) -> Option<Status> {
        self.read("status.json")
    }

    fn history_dir(&self) -> Store {
        Store {
            dir: self.dir.join("history"),
        }
    }

    pub fn remember(&self, status: &Status) {
        if let Some(event) = status.outcome() {
            let name = format!("{}.json", event.at.as_nanosecond());
            let history = self.history_dir();
            // History must never prevent the updater from completing or rolling back.
            if !history.dir.join(&name).exists()
                && let Err(error) = history.write(&name, &event)
            {
                tracing::warn!(%error, "could not save update outcome");
            }
        }
    }

    pub fn history(&self) -> Vec<UpdateEvent> {
        let history = self.history_dir();
        let mut events: Vec<UpdateEvent> = fs::read_dir(&history.dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".json"))
            .filter_map(|name| history.read(&name))
            .collect();

        // Include a result left by a previous version of the updater.
        if let Some(last) = self.status().and_then(|status| status.outcome())
            && !events.iter().any(|event| event.at == last.at)
        {
            events.push(last);
        }
        events
    }

    pub fn state(&self) -> State {
        self.read("state.json").unwrap_or_default()
    }

    pub fn read<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&fs::read(self.dir.join(name)).ok()?).ok()
    }

    /// Replaces a file atomically, so a reader never sees half of it. Uses a unique temp name with
    /// `create_new` (`O_CREAT | O_EXCL`) so a pre-planted symlink in a shared folder is never followed.
    pub fn write<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;

        let temporary = self.dir.join(format!(".{name}.{}.tmp", laravel::str::uuid7()));
        let bytes = serde_json::to_vec_pretty(value)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;

        if let Err(error) = file.write_all(&bytes) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        drop(file);

        if let Err(error) = fs::rename(&temporary, self.dir.join(name)) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }

        Ok(())
    }

    /// Leaves a request for the updater, which answers within a few seconds.
    pub fn ask(&self, command: &Command) -> io::Result<()> {
        let commands = Store { dir: self.commands() };

        // Named by the clock to the nanosecond, so requests are read in the order they were made.
        let at = laravel::now().timestamp().as_nanosecond().max(0);

        commands.write(&format!("{at:020}-{}.json", laravel::str::uuid7()), command)
    }

    /// The requests waiting, oldest first, each removed as it is read.
    pub fn take_commands(&self) -> Vec<Command> {
        let mut files: Vec<PathBuf> = fs::read_dir(self.commands())
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
            .collect();
        files.sort();

        files
            .into_iter()
            .filter_map(|path| {
                let command = serde_json::from_slice(&fs::read(&path).ok()?).ok();
                let _ = fs::remove_file(&path);

                command
            })
            .collect()
    }

    pub fn commands(&self) -> PathBuf {
        self.dir.join("commands")
    }
}

/// The container settings an image supplies. A container inspect shows them merged with what
/// compose set, so a value equal to the old image's own came from the image and is dropped: the
/// new image then supplies its own.
const IMAGE_DEFAULTS: &[&str] = &[
    "Cmd",
    "Entrypoint",
    "WorkingDir",
    "User",
    "ExposedPorts",
    "Volumes",
    "StopSignal",
    "Healthcheck",
    "Shell",
    "OnBuild",
];

/// Where compose records the image a container was created from. A container whose label differs
/// from what its service resolves to now is recreated by the next `docker compose up`.
const COMPOSE_IMAGE: &str = "com.docker.compose.image";

/// The body of `POST /containers/create` for a container like `old` (its inspect) on a new image:
/// every setting the operator or compose gave it, and none the old image (its inspect) gave it.
pub fn recreation(old: &Value, old_image: &Value, new_image: &Image) -> Value {
    let id = old["Id"].as_str().unwrap_or_default();
    let mut config: Map<String, Value> = old["Config"].as_object().cloned().unwrap_or_default();
    let from_image = &old_image["Config"];

    for key in IMAGE_DEFAULTS {
        if config.get(*key).is_some_and(|value| *value == from_image[*key]) {
            config.remove(*key);
        }
    }

    let image_env: Vec<&Value> = from_image["Env"].as_array().into_iter().flatten().collect();
    let env: Vec<Value> = old["Config"]["Env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| !image_env.contains(entry))
        .cloned()
        .collect();
    config.insert("Env".to_owned(), Value::Array(env));

    let mut labels: Map<String, Value> = old["Config"]["Labels"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, value)| from_image["Labels"].get(key.as_str()) != Some(*value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    // shortcut: compose records the image id here with Docker's classic image store; with the
    // containerd store it records a manifest digest, and compose then recreates the container once.
    if labels.get(COMPOSE_IMAGE) == Some(&old_image["Id"]) {
        labels.insert(COMPOSE_IMAGE.to_owned(), json!(new_image.id));
    }
    config.insert("Labels".to_owned(), Value::Object(labels));
    // The name compose uses: the pull moved it to the new image.
    config.insert("Image".to_owned(), old["Config"]["Image"].clone());

    // Docker names a container's host, and gives it an alias, after its twelve-letter short id.
    let short_id = |text: &str| text.len() == 12 && id.starts_with(text);
    if config.get("Hostname").and_then(Value::as_str).is_some_and(short_id) {
        config.remove("Hostname");
    }

    let endpoints: Map<String, Value> = old["NetworkSettings"]["Networks"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(network, endpoint)| {
            let aliases: Vec<&Value> = endpoint["Aliases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|alias| !alias.as_str().is_some_and(short_id))
                .collect();

            (
                network.clone(),
                json!({
                    "Aliases": aliases,
                    "IPAMConfig": endpoint["IPAMConfig"],
                    "Links": endpoint["Links"],
                    "DriverOpts": endpoint["DriverOpts"],
                }),
            )
        })
        .collect();

    config.insert("HostConfig".to_owned(), old["HostConfig"].clone());
    config.insert("NetworkingConfig".to_owned(), json!({ "EndpointsConfig": endpoints }));

    Value::Object(config)
}

/// Matches Docker's container ID and name characters so untrusted state can never inject URL paths.
pub fn is_valid_container_ref(value: &str) -> bool {
    let mut bytes = value.bytes();

    !value.is_empty()
        && value.len() <= 128
        && bytes.next().is_some_and(|first| first.is_ascii_alphanumeric())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

/// The folder a store lives in, for a caller that only has a path.
pub fn store(dir: &Path) -> Store {
    Store { dir: dir.to_owned() }
}
