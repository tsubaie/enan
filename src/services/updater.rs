//! ADMIN-B56: the update cycle. The `updater` service runs the app's own image with the Docker
//! socket and `updater:run`; the app never talks to Docker. It announces a new image of the app's
//! channel, and installs it when Administration asks: back up, swap the container, verify, and put
//! the previous container back when the new one does not come up. The voice worker follows the app.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use laravel::process::Process;
use laravel::task;
use laravel::time::{Span, ToSpan};
use serde_json::{Value, json};

use crate::config::services::Operations;
use crate::services::release_notes;
use crate::support::updater::{
    Command, Image, NEXT, PREVIOUS, Phase, State, Status, Store, is_valid_container_ref, recreation,
};

/// The compose service that works the `voice` queue on the app's image (VOICE-B04).
const WORKER: &str = "voice-worker";

pub struct Updater {
    pub store: Store,
    /// Isolated folder for `state.json` (never writable by the `app` container in production).
    pub state_store: Store,
    /// Docker's unix socket.
    pub socket: String,
    /// The compose service that is the app.
    pub service: String,
    /// Seconds between two checks of the channel.
    pub interval: u64,
    /// Seconds a new container has to become healthy.
    pub health_timeout: u64,
    /// Seconds a container gets to stop.
    pub stop_timeout: u64,
    /// Milliseconds between two looks at the new container while it starts.
    pub pause: i64,
    /// This container, as Docker names it: its id or name.
    pub own: String,
}

impl Updater {
    pub fn from_config() -> Self {
        let config = laravel::config();
        let operations = config.section::<Operations>();

        let store_dir = PathBuf::from(&operations.updater_dir);
        let state_dir = operations
            .updater_state_dir
            .as_deref()
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| store_dir.clone());

        Self {
            store: Store { dir: store_dir },
            state_store: Store { dir: state_dir },
            socket: operations.docker_socket.clone(),
            service: operations.app_service.clone(),
            interval: operations.update_interval_seconds,
            health_timeout: operations.health_timeout_seconds,
            stop_timeout: operations.stop_timeout_seconds,
            pause: 3_000,
            own: operations.hostname.clone().unwrap_or_default(),
        }
    }

    /// Runs until stopped: takes over from the updater that started this one, finishes or
    /// reverses an update a restart interrupted, checks at start and every interval, and answers
    /// Administration's requests within a few seconds.
    pub async fn run(&self) -> laravel::Result<()> {
        // The app runs as another user than this updater, and leaves its requests here.
        fs::create_dir_all(self.store.commands())?;
        fs::set_permissions(self.store.commands(), fs::Permissions::from_mode(0o777))?;

        self.take_over().await?;
        self.recover().await?;
        self.follow_app().await;
        self.check().await?;

        let mut since_check = 0;

        loop {
            task::sleep(5.seconds()).await;
            since_check += 5;

            for command in self.store.take_commands() {
                match command {
                    Command::Check => self.check_now().await?,
                    Command::Install { id } => {
                        if self.install(&id).await? {
                            // Replaced by a new updater: it stops this one.
                            return std::future::pending().await;
                        }
                    }
                }
                since_check = 0;
            }

            if since_check >= self.interval {
                self.check().await?;
                since_check = 0;
            }
        }
    }

    /// Pulls the app's channel and announces an image that is not the running one. A failure is
    /// reported in the status, never raised: the next check tries again.
    pub async fn check(&self) -> laravel::Result<()> {
        self.checked(false).await
    }

    /// Check now: the same, and reads the release notes again in case they were rewritten.
    pub async fn check_now(&self) -> laravel::Result<()> {
        self.checked(true).await
    }

    async fn checked(&self, reread: bool) -> laravel::Result<()> {
        let mut status = self.store.status().unwrap_or_default();
        self.store.remember(&status);

        status.interval_seconds = self.interval;
        status.last_check_at = Some(laravel::now().timestamp());

        match self.look().await {
            Ok((reference, running, candidate)) => {
                // Kept while the images stay the same; an empty answer is asked for again.
                let kept = status.release_notes.take();
                status.release_notes = match &candidate {
                    Some(candidate) => {
                        let kept = kept.filter(|notes| !notes.is_empty() && notes.is_about(&running, candidate));

                        Some(match kept {
                            Some(notes) if !reread => notes,
                            kept => {
                                let read = release_notes::between(&reference, &running, candidate).await;

                                // A failed second reading does not lose the first.
                                kept.filter(|_| read.is_empty()).unwrap_or(read)
                            }
                        })
                    }
                    None => None,
                };
                status.running = Some(running);
                // A finished update's outcome stays until there is something new to say.
                if candidate.is_some() {
                    status.state = "available".to_owned();
                    status.step = None;
                    status.error = None;
                } else if matches!(status.state.as_str(), "" | "checking" | "available") {
                    status.state = "checked".to_owned();
                    status.error = None;
                }
                status.candidate = candidate;
            }
            Err(error) => {
                if matches!(status.state.as_str(), "" | "checking") {
                    status.state = "checked".to_owned();
                }
                status.error = Some(error.to_string());
            }
        }

        self.store.write("status.json", &status)?;

        Ok(())
    }

    /// The tag the app follows, the running image and, when the tag has moved, the image it moved to.
    async fn look(&self) -> laravel::Result<(String, Image, Option<Image>)> {
        let app = self.app().await?;
        let reference = app["Config"]["Image"].as_str().unwrap_or_default().to_owned();
        let running = Image::of(&self.image(app["Image"].as_str().unwrap_or_default()).await?);

        self.pull(&reference).await?;

        let latest = Image::of(&self.image(&reference).await?);

        let candidate = (latest.id != running.id).then_some(latest);

        Ok((reference, running, candidate))
    }

    /// Installs the announced image. `true` when a new updater was started to replace this one.
    pub async fn install(&self, id: &str) -> laravel::Result<bool> {
        let app = self.app().await?;
        let reference = app["Config"]["Image"].as_str().unwrap_or_default().to_owned();
        let target = Image::of(&self.image(&reference).await?);
        let old_image = self.image(app["Image"].as_str().unwrap_or_default()).await?;
        let previous = Image::of(&old_image);

        // The channel moved again since the administrator looked, or nothing is new: announce what is true now.
        if target.id != id || target.id == previous.id {
            self.check().await?;
            return Ok(false);
        }

        let mut status = self.store.status().unwrap_or_default();
        self.store.remember(&status);
        status.candidate = Some(target.clone());
        status.state = "updating".to_owned();
        status.step = Some("backup".to_owned());
        status.error = None;
        status.log = None;
        status.started_at = Some(laravel::now().timestamp());
        status.finished_at = None;
        self.store.write("status.json", &status)?;

        let app_id = app["Id"].as_str().unwrap_or_default().to_owned();
        let name = app["Name"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches('/')
            .to_owned();

        let backup = match self.backup(&app_id).await {
            Ok(backup) => backup,
            Err(error) => {
                // Nothing was touched yet: the app keeps running as it was.
                status.state = "rolled_back".to_owned();
                status.error = Some(error.to_string());
                status.finished_at = Some(laravel::now().timestamp());
                self.store.write("status.json", &status)?;
                self.store.remember(&status);

                return Ok(false);
            }
        };

        status.backup = Some(backup.clone());
        status.restore_command = Some(format!(
            "docker compose exec {} ./enan-rust backup:restore {backup}",
            self.service
        ));
        status.step = Some("switch".to_owned());
        self.store.write("status.json", &status)?;

        let mut state = State {
            phase: Phase::Switching,
            target: Some(target.clone()),
            previous: Some(previous),
            previous_container: Some(app_id.clone()),
            name: Some(name.clone()),
            backup: Some(backup),
        };
        self.state_store.write("state.json", &state)?;

        let switched = async {
            self.docker_allow_not_modified(
                "POST",
                &format!("/containers/{app_id}/stop?t={}", self.stop_timeout),
                None,
            )
            .await?;
            self.docker(
                "POST",
                &format!("/containers/{app_id}/rename?name={name}{PREVIOUS}"),
                None,
            )
            .await?;

            let created = self
                .docker(
                    "POST",
                    &format!("/containers/create?name={name}"),
                    Some(recreation(&app, &old_image, &target)),
                )
                .await?;
            let new_id = created["Id"].as_str().unwrap_or_default().to_owned();

            state.phase = Phase::Verifying;
            self.state_store.write("state.json", &state)?;
            self.docker_allow_not_modified("POST", &format!("/containers/{new_id}/start"), None)
                .await?;

            status.step = Some("verify".to_owned());
            self.store.write("status.json", &status)?;

            self.verify(&new_id, &target).await
        }
        .await;

        match switched {
            Ok(()) => {
                self.complete(&state, status).await?;
                self.follow_app().await;
                self.succeed_self(&target).await
            }
            Err(error) => {
                self.roll_back(&state, status, &error.to_string()).await?;
                Ok(false)
            }
        }
    }

    /// Finishes or reverses an update that a restart of the updater interrupted.
    pub async fn recover(&self) -> laravel::Result<()> {
        let state = self.state_store.state();
        let (Some(name), Some(previous), Some(target)) = (&state.name, &state.previous_container, &state.target) else {
            return Ok(());
        };
        if state.phase == Phase::Idle {
            return Ok(());
        }
        if !is_valid_container_ref(name) || !is_valid_container_ref(previous) {
            return Err(laravel::Error::msg(
                "refusing to recover from state.json with invalid container identifiers",
            ));
        }

        let status = self.store.status().unwrap_or_default();
        let current = self.docker("GET", &format!("/containers/{name}/json"), None).await.ok();
        let new_id = current
            .as_ref()
            .and_then(|container| container["Id"].as_str())
            .filter(|id| id != previous);

        match new_id {
            Some(id) => match self.verify(id, target).await {
                Ok(()) => self.complete(&state, status).await,
                Err(error) => self.roll_back(&state, status, &error.to_string()).await,
            },
            None => {
                self.roll_back(&state, status, "the updater stopped before the new container was made")
                    .await
            }
        }
    }

    /// A worker that stays behind never fails the app's update: the next start tries again.
    async fn follow_app(&self) {
        if self.state_store.state().phase != Phase::Idle {
            return;
        }
        if let Err(error) = self.move_workers().await {
            tracing::warn!(%error, "the voice worker was not moved to the app's image");
        }
    }

    /// Makes the worker again on the image the app runs, and finishes a move a restart interrupted.
    /// The new container is made before the old one goes, so a failure leaves the old one working.
    pub async fn move_workers(&self) -> laravel::Result<()> {
        let app = self.app().await?;
        let target = Image::of(&self.image(app["Image"].as_str().unwrap_or_default()).await?);

        let mut workers = Vec::new();
        for listed in self.listed(WORKER).await? {
            let id = listed["Id"].as_str().unwrap_or_default();
            workers.push(self.docker("GET", &format!("/containers/{id}/json"), None).await?);
        }
        let name_of = |worker: &Value| {
            worker["Name"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches('/')
                .to_owned()
        };
        // A worker someone gave another tag is left alone.
        let (current, behind): (Vec<_>, Vec<_>) = workers
            .into_iter()
            .filter(|worker| worker["Config"]["Image"] == app["Config"]["Image"])
            .partition(|worker| worker["Image"] == app["Image"]);
        let behind: Vec<_> = behind
            .into_iter()
            .filter(|worker| !name_of(worker).ends_with(NEXT))
            .collect();

        for worker in &behind {
            let (id, name) = (worker["Id"].as_str().unwrap_or_default(), name_of(worker));
            let image = self.image(worker["Image"].as_str().unwrap_or_default()).await?;
            let _ = self
                .docker("DELETE", &format!("/containers/{name}{NEXT}?force=1"), None)
                .await;
            let created = self
                .docker(
                    "POST",
                    &format!("/containers/create?name={name}{NEXT}"),
                    Some(recreation(worker, &image, &target)),
                )
                .await?;
            let new_id = created["Id"].as_str().unwrap_or_default();

            // No `t`: Docker waits the worker's own grace period, so a running job can finish.
            let (code, text) = self
                .request("POST", &format!("/containers/{id}/stop"), None, 15.minutes())
                .await?;
            if code >= 300 && code != 304 {
                return Err(laravel::Error::msg(format!("stopping {name} failed: {text}")));
            }
            self.docker("DELETE", &format!("/containers/{id}?force=1"), None)
                .await?;
            self.take_name(new_id, &name).await?;
        }

        for worker in &current {
            let name = name_of(worker);
            if let Some(base) = name.strip_suffix(NEXT)
                && !behind.iter().any(|old| name_of(old) == base)
            {
                self.take_name(worker["Id"].as_str().unwrap_or_default(), base).await?;
            }
        }

        Ok(())
    }

    async fn take_name(&self, id: &str, name: &str) -> laravel::Result<()> {
        self.docker("POST", &format!("/containers/{id}/rename?name={name}"), None)
            .await?;
        self.docker_allow_not_modified("POST", &format!("/containers/{id}/start"), None)
            .await?;

        Ok(())
    }

    /// Waits until the container runs and its `/health` reaches the database and names the image.
    async fn verify(&self, id: &str, expected: &Image) -> laravel::Result<()> {
        let started = std::time::Instant::now();

        loop {
            let waiting_for = match self.docker("GET", &format!("/containers/{id}/json"), None).await {
                // With a restart policy a container that exits is started again, so a restart is a stop.
                Ok(container)
                    if container["State"]["Running"] != json!(true)
                        || container["State"]["Restarting"] == json!(true)
                        || container["RestartCount"].as_u64().is_some_and(|count| count > 0) =>
                {
                    return Err(laravel::Error::msg("the container stopped"));
                }
                Ok(container) => match self.health(&container).await {
                    Ok(health) if health["db"] != json!(true) => "/health reports db: false".to_owned(),
                    Ok(health) => match (&expected.revision, health["revision"].as_str()) {
                        (Some(expected), found) if found != Some(expected.as_str()) => {
                            format!(
                                "/health reports revision {}, expected {expected}",
                                found.unwrap_or("none")
                            )
                        }
                        _ => return Ok(()),
                    },
                    Err(error) => error.to_string(),
                },
                Err(error) => error.to_string(),
            };

            if started.elapsed().as_secs() >= self.health_timeout {
                return Err(laravel::Error::msg(format!(
                    "not healthy within {} seconds: {waiting_for}",
                    self.health_timeout
                )));
            }
            task::sleep(self.pause.milliseconds()).await;
        }
    }

    /// Removes the replaced container; its image stays as the way back.
    async fn complete(&self, state: &State, mut status: Status) -> laravel::Result<()> {
        if let Some(previous) = &state.previous_container
            && is_valid_container_ref(previous)
        {
            let _ = self
                .docker("DELETE", &format!("/containers/{previous}?force=1"), None)
                .await;
        }

        self.state_store.write("state.json", &State::default())?;

        status.state = "updated".to_owned();
        status.step = None;
        status.error = None;
        status.running = state.target.clone();
        status.candidate = None;
        status.release_notes = None;
        status.finished_at = Some(laravel::now().timestamp());
        self.store.write("status.json", &status)?;
        self.store.remember(&status);

        Ok(())
    }

    /// Puts the previous container back after a failed switch or verification. The database is
    /// never restored: the status names the backup and the command, for a person.
    async fn roll_back(&self, state: &State, mut status: Status, cause: &str) -> laravel::Result<()> {
        let (Some(name), Some(previous)) = (&state.name, &state.previous_container) else {
            return Ok(());
        };
        if !is_valid_container_ref(name) || !is_valid_container_ref(previous) {
            return Err(laravel::Error::msg(
                "refusing to roll back with invalid container identifiers",
            ));
        }

        let reversed = async {
            if let Ok(current) = self.docker("GET", &format!("/containers/{name}/json"), None).await
                && let Some(id) = current["Id"].as_str().filter(|id| id != previous)
            {
                status.log = self.logs(id).await.ok();
                // Stopped first, so it gets its grace period rather than the kill a forced remove sends.
                let _ = self
                    .docker_allow_not_modified("POST", &format!("/containers/{id}/stop?t={}", self.stop_timeout), None)
                    .await;
                self.docker("DELETE", &format!("/containers/{id}?force=1"), None)
                    .await?;
            }

            // Skip rename only if the previous container still has its original name; otherwise surface rename errors.
            let previous_info = self
                .docker("GET", &format!("/containers/{previous}/json"), None)
                .await?;
            let previous_name = previous_info["Name"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches('/');
            if previous_name != name.as_str() {
                self.docker("POST", &format!("/containers/{previous}/rename?name={name}"), None)
                    .await?;
            }
            self.docker_allow_not_modified("POST", &format!("/containers/{previous}/start"), None)
                .await
        }
        .await;

        status.finished_at = Some(laravel::now().timestamp());
        status.running = state.previous.clone();
        status.candidate = state.target.clone();

        match reversed {
            Ok(_) => {
                self.state_store.write("state.json", &State::default())?;
                status.state = "rolled_back".to_owned();
                status.error = Some(cause.to_owned());
            }
            // The phase is kept: the next start of the updater tries to put the container back again.
            Err(error) => {
                status.state = "rollback_failed".to_owned();
                status.error = Some(format!("{cause}; rolling back also failed: {error}"));
            }
        }

        self.store.write("status.json", &status)?;
        self.store.remember(&status);

        Ok(())
    }

    /// The app's image is the updater's too. When this container still runs the previous one, a
    /// new updater is started on the new image; it stops this one and takes its name (`take_over`).
    async fn succeed_self(&self, target: &Image) -> laravel::Result<bool> {
        let own = self
            .docker("GET", &format!("/containers/{}/json", self.own), None)
            .await?;

        if own["Image"].as_str() == Some(target.id.as_str()) || own["Config"]["Image"] == Value::Null {
            return Ok(false);
        }

        let name = own["Name"].as_str().unwrap_or_default().trim_start_matches('/');
        let own_image = self.image(own["Image"].as_str().unwrap_or_default()).await?;
        let created = self
            .docker(
                "POST",
                &format!("/containers/create?name={name}{NEXT}"),
                Some(recreation(&own, &own_image, target)),
            )
            .await?;

        self.docker_allow_not_modified(
            "POST",
            &format!("/containers/{}/start", created["Id"].as_str().unwrap_or_default()),
            None,
        )
        .await?;

        Ok(true)
    }

    /// A new updater's first act: stop and remove the one that started it, and take its name.
    async fn take_over(&self) -> laravel::Result<()> {
        let own = self
            .docker("GET", &format!("/containers/{}/json", self.own), None)
            .await?;
        let Some(name) = own["Name"]
            .as_str()
            .and_then(|name| name.trim_start_matches('/').strip_suffix(NEXT))
        else {
            return Ok(());
        };

        if self
            .docker("GET", &format!("/containers/{name}/json"), None)
            .await
            .is_ok()
        {
            let _ = self
                .docker_allow_not_modified("POST", &format!("/containers/{name}/stop?t=10"), None)
                .await;
            self.docker("DELETE", &format!("/containers/{name}?force=1"), None)
                .await?;
        }
        self.docker("POST", &format!("/containers/{}/rename?name={name}", self.own), None)
            .await?;

        Ok(())
    }

    /// The app's container: the compose service beside this one.
    async fn app(&self) -> laravel::Result<Value> {
        let found = self.listed(&self.service).await?;
        // Not the container an unfinished update set aside.
        let id = found
            .iter()
            .find(|container| {
                !container["Names"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|name| name.as_str().is_some_and(|name| name.ends_with(PREVIOUS)))
            })
            .and_then(|container| container["Id"].as_str())
            .ok_or_else(|| laravel::Error::msg(format!("no container of the service {}", self.service)))?;

        self.docker("GET", &format!("/containers/{id}/json"), None).await
    }

    /// Every container of a service in this updater's compose project.
    async fn listed(&self, service: &str) -> laravel::Result<Vec<Value>> {
        let own = self
            .docker("GET", &format!("/containers/{}/json", self.own), None)
            .await?;
        let project = own["Config"]["Labels"]["com.docker.compose.project"]
            .as_str()
            .ok_or_else(|| laravel::Error::msg("the updater is not a compose service; it cannot find the app"))?;
        let filters = json!({ "label": [
            format!("com.docker.compose.project={project}"),
            format!("com.docker.compose.service={service}"),
        ]});
        let found = self
            .docker(
                "GET",
                &format!("/containers/json?all=1&filters={}", urlencode(&filters.to_string())),
                None,
            )
            .await?;

        Ok(found.as_array().cloned().unwrap_or_default())
    }

    async fn image(&self, name: &str) -> laravel::Result<Value> {
        self.docker("GET", &format!("/images/{name}/json"), None).await
    }

    /// Downloads whatever the reference names now. Slow on a new release, so it has its own deadline.
    async fn pull(&self, reference: &str) -> laravel::Result<()> {
        let path = pull_path(reference);
        let (code, body) = self.request("POST", &path, None, 30.minutes()).await?;

        // Docker answers 200 and reports a failed pull in the stream.
        if code >= 300 || body.contains("\"error\"") {
            return Err(laravel::Error::msg(format!(
                "pulling {reference} failed: {}",
                tail(&body, 3)
            )));
        }

        Ok(())
    }

    /// Runs the app's own backup command in its container and returns the backup's id.
    async fn backup(&self, container: &str) -> laravel::Result<String> {
        let exec = self
            .docker(
                "POST",
                &format!("/containers/{container}/exec"),
                Some(json!({ "Cmd": ["./enan-rust", "backup:create"], "AttachStdout": true, "AttachStderr": true })),
            )
            .await?;
        let exec_id = exec["Id"].as_str().unwrap_or_default();
        let (_, output) = self
            .request(
                "POST",
                &format!("/exec/{exec_id}/start"),
                Some(json!({ "Detach": false })),
                30.minutes(),
            )
            .await?;
        let finished = self.docker("GET", &format!("/exec/{exec_id}/json"), None).await?;

        if finished["ExitCode"] != json!(0) {
            return Err(laravel::Error::msg(format!(
                "backup:create failed: {}",
                tail(&output, 5)
            )));
        }

        // The stream frames each line with a binary header, so the id is searched for, not parsed.
        output
            .rsplit_once("{\"id\":\"")
            .and_then(|(_, rest)| rest.split('"').next())
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| laravel::Error::msg("backup:create printed no backup id"))
    }

    async fn logs(&self, container: &str) -> laravel::Result<String> {
        let (_, output) = self
            .request(
                "GET",
                &format!("/containers/{container}/logs?stdout=1&stderr=1&tail=50"),
                None,
                1.minutes(),
            )
            .await?;

        // Each line carries an eight-byte header; what is not text is dropped.
        Ok(output
            .chars()
            .filter(|letter| !letter.is_control() || *letter == '\n')
            .collect())
    }

    /// The container's `/health`, asked on a network this container shares with it.
    async fn health(&self, container: &Value) -> laravel::Result<Value> {
        let own = self
            .docker("GET", &format!("/containers/{}/json", self.own), None)
            .await?;
        let shared = |network: &&String| own["NetworkSettings"]["Networks"].get(network.as_str()).is_some();
        let networks = container["NetworkSettings"]["Networks"].as_object();
        let address = networks
            .into_iter()
            .flat_map(|networks| networks.iter())
            .filter(|(network, _)| shared(network))
            .find_map(|(_, endpoint)| endpoint["IPAddress"].as_str().filter(|address| !address.is_empty()))
            .ok_or_else(|| laravel::Error::msg("the new container shares no network with the updater"))?;
        // Outside local development the app answers only for the host in APP_URL.
        let host = app_url_host(&laravel::config().app.url).to_owned();
        let result = Process::new([
            "curl".to_owned(),
            "-sS".to_owned(),
            "-m".to_owned(),
            "5".to_owned(),
            "-H".to_owned(),
            format!("Host: {host}"),
            format!("http://{address}:8000/health"),
        ])
        .run()
        .await?;

        if result.failed() {
            return Err(laravel::Error::msg(format!(
                "/health: {}",
                result.error_output().trim()
            )));
        }

        Ok(serde_json::from_str(&result.output())?)
    }

    /// One call of Docker's API that must succeed, as JSON (null for an empty answer).
    async fn docker(&self, method: &str, path: &str, body: Option<Value>) -> laravel::Result<Value> {
        self.docker_with(method, path, body, false).await
    }

    /// Like `docker`, also treating HTTP `304 Not Modified` as success (returned by `/stop` and `/start`).
    async fn docker_allow_not_modified(&self, method: &str, path: &str, body: Option<Value>) -> laravel::Result<Value> {
        self.docker_with(method, path, body, true).await
    }

    async fn docker_with(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        allow_not_modified: bool,
    ) -> laravel::Result<Value> {
        let (code, text) = self.request(method, path, body, 2.minutes()).await?;

        if allow_not_modified && code == 304 {
            return Ok(Value::Null);
        }
        if code >= 300 {
            let message = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|answer| answer["message"].as_str().map(str::to_owned))
                .unwrap_or(text);

            return Err(laravel::Error::msg(format!(
                "Docker answered {code} to {method} {path}: {message}"
            )));
        }

        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// curl is in the image and speaks to a unix socket, so Docker needs no client library here.
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        deadline: Span,
    ) -> laravel::Result<(u16, String)> {
        let mut command = vec![
            "curl".to_owned(),
            "-sS".to_owned(),
            "--unix-socket".to_owned(),
            self.socket.clone(),
            "-X".to_owned(),
            method.to_owned(),
            format!("http://docker{path}"),
            "-w".to_owned(),
            "\n%{http_code}".to_owned(),
        ];
        let payload = body.map(|body| {
            command.extend([
                "-H".to_owned(),
                "Content-Type: application/json".to_owned(),
                "--data-binary".to_owned(),
                "@-".to_owned(),
            ]);
            body.to_string()
        });

        let mut process = Process::new(command).timeout(deadline);
        if let Some(payload) = payload {
            process = process.input(payload);
        }
        let result = process.run().await?;

        if result.failed() {
            return Err(laravel::Error::msg(format!(
                "Docker did not answer {method} {path}: {}",
                result.error_output().trim()
            )));
        }

        let output = result.output().into_owned();
        let (text, code) = output.rsplit_once('\n').unwrap_or(("", output.as_str()));

        Ok((code.trim().parse().unwrap_or(0), text.to_owned()))
    }
}

fn pull_path(reference: &str) -> String {
    if reference.contains('@') {
        return format!("/images/create?fromImage={}", urlencode(reference));
    }

    let (repository, tag) = match reference.rsplit_once(':') {
        Some((repository, tag)) if !tag.contains('/') => (repository, tag),
        _ => (reference, "latest"),
    };

    format!(
        "/images/create?fromImage={}&tag={}",
        urlencode(repository),
        urlencode(tag)
    )
}

fn app_url_host(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
}

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();

    all[all.len().saturating_sub(lines)..].join("\n")
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{app_url_host, pull_path};

    #[test]
    fn pull_path_handles_tags_ports_and_sha256_digests() {
        assert_eq!(
            pull_path("ghcr.io/org/enan:v1.2.3"),
            "/images/create?fromImage=ghcr.io/org/enan&tag=v1.2.3"
        );
        assert_eq!(
            pull_path("registry:5000/org/enan"),
            "/images/create?fromImage=registry%3A5000/org/enan&tag=latest"
        );
        assert_eq!(
            pull_path("ghcr.io/org/enan@sha256:abcdef0123"),
            "/images/create?fromImage=ghcr.io/org/enan%40sha256%3Aabcdef0123"
        );
    }

    #[test]
    fn app_url_host_strips_scheme_and_trailing_path() {
        assert_eq!(app_url_host("https://enan.example.com/"), "enan.example.com");
        assert_eq!(
            app_url_host("https://enan.example.com:8443/app?x=1"),
            "enan.example.com:8443"
        );
        assert_eq!(app_url_host("http://localhost:8000"), "localhost:8000");
    }
}
