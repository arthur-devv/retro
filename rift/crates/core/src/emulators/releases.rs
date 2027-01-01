//! What the latest version of each emulator is, and where to get it.

use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::Value;
use url::Url;

use super::registry::{Release, Source, emulator};
use super::version::without_prefix;
use crate::network::{Failure, Network, Reply};

const METADATA_LIMIT: usize = 8 * 1024 * 1024;
const DOWNLOAD_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// Ask for something. Anything but a plain answer is explained.
pub async fn fetch(network: &dyn Network, url: Url) -> Result<Reply, String> {
    let host = url.host_str().unwrap_or_default().to_owned();
    let reply = network
        .get(url.into())
        .await
        .map_err(|e| explain(e, &host))?;
    match reply.status {
        200 => Ok(reply),
        403 | 429 => Err(format!(
            "{host} is limiting requests. Try again in an hour."
        )),
        404 => Err(format!("{host} no longer has this release.")),
        status => Err(format!("{host} answered with an error ({status}).")),
    }
}

pub fn explain(failure: Failure, host: &str) -> String {
    match failure {
        Failure::TimedOut => format!("The connection to {host} timed out."),
        Failure::Unreachable => format!("Could not reach {host}. Check your connection."),
        Failure::TooLarge => format!("{host} sent more than Rift accepts."),
    }
}

pub(crate) async fn json(network: &dyn Network, url: Url) -> Result<Value, String> {
    let host = url.host_str().unwrap_or_default().to_owned();
    let mut reply = fetch(network, url).await?;
    let mut bytes = Vec::new();
    while let Some(piece) = reply.body.recv().await {
        bytes.extend(piece.map_err(|e| explain(e, &host))?);
        if bytes.len() > METADATA_LIMIT {
            break;
        }
    }
    // Whatever is missing from it is noticed where it is read.
    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

// ── official releases ────────────────────────────────────────────────

/// One file of an official release, fit to be downloaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub version: String,
    pub published: String,
    pub name: String,
    pub url: Url,
    pub size: u64,
    pub sha256: String,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn parse_release(json: &Value, release: &Release) -> Result<Asset, String> {
    static SHA256: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\Asha256:([0-9a-f]{64})\z").unwrap());
    let published = text(&json["published_at"]);
    let version = match release.version.as_str() {
        "tag" => text(&json["tag_name"]),
        "name" => text(&json["name"]),
        _ => published.get(..10).unwrap_or_default(),
    };
    if version.is_empty() || published.is_empty() {
        return Err("The release information could not be read.".into());
    }
    let pattern = Regex::new(&release.asset).expect("checked by a test");
    let assets = json["assets"].as_array().into_iter().flatten();
    let asset = assets
        .into_iter()
        .find(|a| pattern.is_match(text(&a["name"])))
        .ok_or("The latest release has no build for this system.")?;
    let sha256 = SHA256
        .captures(text(&asset["digest"]))
        .ok_or("The latest release has no published checksum, so Rift will not install it.")?[1]
        .to_owned();
    let url = Url::parse(text(&asset["browser_download_url"]))
        .ok()
        .filter(|u| u.scheme() == "https" && u.host_str() == Some("github.com"));
    let size = asset["size"]
        .as_u64()
        .filter(|s| (1..=DOWNLOAD_LIMIT).contains(s));
    let (Some(url), Some(size)) = (url, size) else {
        return Err("The release information is not what Rift expects.".into());
    };
    Ok(Asset {
        version: without_prefix(version).into(),
        published: published.into(),
        name: text(&asset["name"]).into(),
        url,
        size,
        sha256,
    })
}

pub async fn latest_release(network: &dyn Network, release: &Release) -> Result<Asset, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        release.repository
    );
    let url = Url::parse(&url).expect("a repository from the registry");
    parse_release(&json(network, url).await?, release)
}

// ── update checks ────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Latest {
    pub source: Source,
    pub version: String,
    pub published: String,
}

/// What to look up for one emulator.
#[derive(Debug, Clone)]
pub struct Query {
    pub id: String,
    pub source: Source,
    /// Not of an official release.
    pub package: String,
}

fn arch_version(json: &Value) -> Option<String> {
    let results = json["results"].as_array()?;
    // The same name can also wait in a testing repository.
    let package = results
        .iter()
        .find(|p| !text(&p["repo"]).contains("testing"))?;
    let epoch = match package["epoch"].as_u64() {
        Some(epoch) if epoch > 0 => format!("{epoch}:"),
        _ => String::new(),
    };
    let (version, release) = (text(&package["pkgver"]), text(&package["pkgrel"]));
    (!version.is_empty()).then(|| format!("{epoch}{version}-{release}"))
}

/// Look up everything at once: what could be found, and the first problem.
pub async fn check(
    network: Arc<dyn Network>,
    queries: Vec<Query>,
) -> (Vec<(String, Latest)>, Result<(), String>) {
    let (aur, others): (Vec<_>, Vec<_>) =
        queries.into_iter().partition(|q| q.source == Source::Aur);
    let mut lookups = tokio::task::JoinSet::new();
    let one = |id: String, source, version: String| {
        let published = String::new();
        let latest = Latest {
            source,
            version,
            published,
        };
        vec![(id, latest)]
    };
    for query in others {
        let network = network.clone();
        lookups.spawn(async move {
            let network = &*network;
            let address = |base: &str| Url::parse(base).expect("a fixed address");
            match query.source {
                Source::Upstream => {
                    let player = emulator(&query.id).expect("a known emulator");
                    let release = player.method(Source::Upstream);
                    let Some(release) = release.and_then(|m| m.release.as_ref()) else {
                        return Ok(vec![]);
                    };
                    let asset = latest_release(network, release)
                        .await
                        .map_err(|e| format!("{}: {e}", player.name))?;
                    let latest = Latest {
                        source: Source::Upstream,
                        version: asset.version,
                        published: asset.published,
                    };
                    Ok(vec![(query.id, latest)])
                }
                Source::System => {
                    let mut url = address("https://archlinux.org/packages/search/json/");
                    url.query_pairs_mut().append_pair("name", &query.package);
                    let version = arch_version(&json(network, url).await?).unwrap_or_default();
                    Ok(one(query.id, Source::System, version))
                }
                Source::Flatpak => {
                    let mut url = address("https://flathub.org/api/v2/appstream/");
                    url.path_segments_mut()
                        .expect("an address with a path")
                        .pop_if_empty()
                        .push(&query.package);
                    let app = json(network, url).await?;
                    let version = text(&app["releases"][0]["version"]).to_owned();
                    Ok(one(query.id, Source::Flatpak, version))
                }
                Source::Aur | Source::External => Ok(vec![]),
            }
        });
    }
    if !aur.is_empty() {
        // The AUR answers for all of them together.
        let mut url = Url::parse("https://aur.archlinux.org/rpc/v5/info").expect("fixed");
        url.query_pairs_mut()
            .extend_pairs(aur.iter().map(|q| ("arg[]", &q.package)));
        lookups.spawn(async move {
            let json = json(&*network, url).await?;
            let results = json["results"].as_array().cloned().unwrap_or_default();
            let mut versions = Vec::new();
            for package in results {
                let ours = aur.iter().find(|q| q.package == text(&package["Name"]));
                if let Some(query) = ours {
                    let version = text(&package["Version"]).to_owned();
                    versions.extend(one(query.id.clone(), Source::Aur, version));
                }
            }
            Ok::<_, String>(versions)
        });
    }
    let (mut found, mut outcome) = (Vec::new(), Ok(()));
    while let Some(lookup) = lookups.join_next().await {
        match lookup.map_err(|e| e.to_string()).flatten() {
            Ok(versions) => found.extend(versions),
            Err(why) => outcome = outcome.and(Err(why)),
        }
    }
    found.retain(|(_, latest)| !latest.version.is_empty());
    (found, outcome)
}

#[cfg(test)]
mod tests {
    use super::super::registry::emulators;
    use super::*;
    use serde_json::json;

    #[test]
    fn every_official_release_can_be_matched() {
        for release in emulators()
            .iter()
            .filter_map(|e| e.method(Source::Upstream))
        {
            let release = release.release.as_ref().expect("where to find it");
            assert!(Regex::new(&release.asset).is_ok(), "{}", release.repository);
            assert!(["tag", "name", "date"].contains(&release.version.as_str()));
        }
    }

    #[test]
    fn accepts_only_a_release_it_can_verify() {
        let release = emulator(if cfg!(windows) { "melonds" } else { "mgba" })
            .unwrap()
            .method(Source::Upstream)
            .unwrap();
        let release = release.release.as_ref().unwrap();
        let good = json!({
            "tag_name": "v0.11.0", "name": "x", "published_at": "2026-01-01T00:00:00Z",
            "assets": [{
                "name": if cfg!(windows) { "melonDS-0.11.0-windows-x86_64.zip" } else { "mGBA-0.11.0-appimage-x64.appimage" }, "size": 5,
                "browser_download_url": "https://github.com/mgba-emu/mgba/releases/download/0.11.0/a",
                "digest": format!("sha256:{}", "a".repeat(64)),
            }],
        })
        .to_string();
        let parse =
            |text: &str| parse_release(&serde_json::from_str(text).unwrap_or_default(), release);
        assert_eq!(parse(&good).unwrap().version, "0.11.0");
        for (from, to, why) in [
            ("sha256:", "md5:", "checksum"),
            (
                if cfg!(windows) {
                    "windows-x86_64"
                } else {
                    "appimage-x64"
                },
                "other-arm64",
                "no build",
            ),
            ("https://github.com", "http://github.com", "expects"),
            ("https://github.com", "https://example.com", "expects"),
            ("\"size\":5", "\"size\":0", "expects"),
            ("published_at", "x", "could not be read"),
        ] {
            let error = parse(&good.replace(from, to)).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        assert!(parse("oops").is_err());
    }

    #[test]
    fn skips_testing_repositories() {
        let json = json!({ "results": [
            { "repo": "extra-testing", "epoch": 1, "pkgver": "9", "pkgrel": "1" },
            { "repo": "extra", "epoch": 1, "pkgver": "2609", "pkgrel": "2" },
        ]});
        assert_eq!(arch_version(&json).as_deref(), Some("1:2609-2"));
        assert_eq!(arch_version(&Value::Null), None);
    }
}
