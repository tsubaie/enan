//! ADMIN-B79: asks GitHub what changed. Only the updater calls this, during a check, and a failure
//! is never an error: the notes come back empty and the next check asks again.

use laravel::http::client::{self, reqwest};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::support::updater::{Image, Release, ReleaseNotes};

const API: &str = "https://api.github.com";
const DEFAULT_REPOSITORY: &str = "tsubaie/enan";
const MAX_RELEASES: usize = 10;
const MAX_COMMITS: usize = 25;
const MAX_BYTES: usize = 50 * 1024;

/// `edge` moves with every commit, so it is told of commits; any other tag, of releases. The image's
/// version cannot say which: an edge build keeps the number of the release before it.
pub async fn between(reference: &str, running: &Image, candidate: &Image) -> ReleaseNotes {
    let repository = repository(candidate.source.as_deref());
    let notes = ReleaseNotes {
        running: running.id.clone(),
        candidate: candidate.id.clone(),
        url: format!("https://github.com/{repository}/releases"),
        ..ReleaseNotes::default()
    };

    let asked = if reference.ends_with(":edge") {
        commits(&repository, running, candidate, notes.clone()).await
    } else {
        releases(&repository, running, candidate, notes.clone()).await
    };

    asked.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read what changed from GitHub");
        notes
    })
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    published_at: Option<Timestamp>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

async fn releases(
    repository: &str,
    running: &Image,
    candidate: &Image,
    mut notes: ReleaseNotes,
) -> laravel::Result<ReleaseNotes> {
    let Some(newest) = candidate.version.as_deref().and_then(numbers) else {
        return Ok(notes);
    };
    let oldest = running.version.as_deref().and_then(numbers);
    let found: Vec<GitHubRelease> = get(&format!("{API}/repos/{repository}/releases?per_page=100")).await?;

    let mut new: Vec<(Vec<u64>, GitHubRelease)> = found
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| Some((numbers(release.tag_name.strip_prefix('v')?)?, release)))
        .filter(|(version, _)| match &oldest {
            Some(oldest) => version > oldest && *version <= newest,
            None => *version == newest,
        })
        .collect();
    new.sort_by(|(a, _), (b, _)| b.cmp(a));

    // The release is made after its image is tagged: until it is there, say nothing and ask again.
    if new.first().is_none_or(|(version, _)| *version != newest) {
        return Ok(notes);
    }

    notes.truncated = new.len() > MAX_RELEASES;
    let mut room = MAX_BYTES;

    for (_, release) in new.into_iter().take(MAX_RELEASES) {
        let mut body = release.body.unwrap_or_default();

        if body.len() > room {
            body.truncate(body.floor_char_boundary(room));
            notes.truncated = true;
        }
        room -= body.len();
        notes.releases.push(Release {
            version: release.tag_name.trim_start_matches('v').to_owned(),
            published_at: release.published_at,
            body,
            html: None,
        });
    }

    Ok(notes)
}

#[derive(Deserialize)]
struct Comparison {
    total_commits: usize,
    commits: Vec<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    commit: CommitDetails,
}

#[derive(Deserialize)]
struct CommitDetails {
    message: String,
}

async fn commits(
    repository: &str,
    running: &Image,
    candidate: &Image,
    mut notes: ReleaseNotes,
) -> laravel::Result<ReleaseNotes> {
    let (Some(base), Some(head)) = (commit_id(running), commit_id(candidate)) else {
        return Ok(notes);
    };
    notes.url = format!("https://github.com/{repository}/compare/{base}...{head}");

    // shortcut: GitHub lists the oldest 250 first; past that, the newest titles need its later pages.
    let compared: Comparison = get(&format!("{API}/repos/{repository}/compare/{base}...{head}")).await?;

    notes.truncated = compared.total_commits > MAX_COMMITS;
    notes.commits = compared
        .commits
        .iter()
        .rev()
        .take(MAX_COMMITS)
        .filter_map(|commit| commit.commit.message.lines().next())
        .map(str::to_owned)
        .collect();

    Ok(notes)
}

async fn get<T: DeserializeOwned>(url: &str) -> laravel::Result<T> {
    Ok(client::get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "enan-updater")
        .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
        .timeout(10.seconds())
        .ensure_successful()
        .await?
        .json()?)
}

/// `owner/name` from the image's source label; anything that is not a plain GitHub address is ignored.
fn repository(source: Option<&str>) -> String {
    let part = |text: &str| {
        !matches!(text, "" | "." | "..")
            && text
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '.' | '-'))
    };

    source
        .and_then(|source| source.strip_prefix("https://github.com/"))
        .filter(|path| {
            path.split_once('/')
                .is_some_and(|(owner, name)| part(owner) && part(name))
        })
        .unwrap_or(DEFAULT_REPOSITORY)
        .to_owned()
}

/// A calendar version as numbers, so `2026.12.10` follows `2026.12.9`.
fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

fn commit_id(image: &Image) -> Option<&str> {
    image
        .revision
        .as_deref()
        .filter(|revision| revision.len() >= 7 && revision.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::repository;

    #[test]
    fn admin_b79_only_a_plain_github_address_names_the_repository() {
        assert_eq!(repository(Some("https://github.com/office/enan")), "office/enan");
        for other in [
            "https://example.com/office/enan",
            "https://github.com/office/enan/../..",
            "https://github.com/../enan",
            "https://github.com/office/enan?x=1",
        ] {
            assert_eq!(repository(Some(other)), "tsubaie/enan", "{other}");
        }
    }
}
