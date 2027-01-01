//! Asking GitHub. Requests go out one after another, and a request to wait is
//! honoured: https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;
use url::Url;

use crate::emulators::releases::explain;
use crate::network::{Failure, Network, Request, Sent};

const API: &str = "https://api.github.com";
const LIMIT: usize = 48 * 1024 * 1024;
/// Longer than this is better tried again another day.
const PATIENCE: u64 = 15 * 60;
const LIMITED: &str = "GitHub is limiting requests. Rift goes on another time.";
/// Seconds before trying again after the connection broke.
const PAUSES: [u64; 3] = [2, 5, 15];

/// One file of a release.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub size: u64,
    /// Empty when GitHub has none, as for old releases.
    pub sha256: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub published: String,
    /// Marked as a test version.
    pub test: bool,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Repository {
    pub id: u64,
    /// `owner/name`.
    pub name: String,
    pub about: String,
    pub topics: Vec<String>,
    pub fork_of: String,
    pub archived: bool,
    pub stars: u32,
    pub licence: String,
    /// The setup file in the repository. The one in a release counts.
    pub manifest: Option<String>,
    /// Newest first.
    pub releases: Vec<Release>,
}

impl Repository {
    /// The name without its owner.
    pub fn short_name(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or_default()
    }
}

/// As much of a repository as says whether to look closer.
#[derive(Debug, Clone, PartialEq)]
pub struct Sighting {
    pub node: String,
    pub id: u64,
    pub name: String,
    /// Release and repository change marker, or empty without a release.
    pub released: String,
}

/// What a search shows of a repository. Nothing about its releases.
#[derive(Debug, Clone)]
pub struct Hit {
    pub node: String,
    /// A fork nobody has changed since it was made.
    pub untouched: bool,
    pub repository: Repository,
}

pub struct Page {
    pub total: u64,
    pub found: Vec<Hit>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// GitHub does not know this token.
    SignIn,
    Other(String),
}

impl Trouble {
    pub fn text(&self) -> String {
        match self {
            Self::SignIn => "GitHub no longer accepts your sign-in.".into(),
            Self::Other(why) => why.clone(),
        }
    }
}

/// Why an answer did not come this time.
enum Later {
    /// GitHub asks to wait this many seconds.
    Wait(u64),
    /// The same, but only with this kind of question.
    Spent(u64),
    Broken(Failure),
}

/// GitHub counts these apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Desk {
    Graph,
    Code,
    Search,
    Other,
}

const MINUTE: Duration = Duration::from_secs(60);
/// GitHub allows 90 seconds of its time in a minute, 60 of them for GraphQL,
/// and says to take how long an answer takes for that.
const ALL_TIME: Duration = Duration::from_secs(80);
const GRAPH_TIME: Duration = Duration::from_secs(55);

/// Keeps requests that run side by side within what GitHub allows.
#[derive(Default)]
struct Pace {
    /// When an answer was there, how long it took, and from where.
    spent: VecDeque<(Instant, Duration, Desk)>,
    /// Nothing more to be had here until then.
    empty: HashMap<Desk, Instant>,
    usage: BTreeMap<Desk, Usage>,
}

/// What was asked of one desk, to see where the time goes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub asked: u32,
    pub took: Duration,
    /// How long requests were held back.
    pub held: Duration,
}

impl Pace {
    /// How long to hold back a request.
    fn hold(&mut self, desk: Desk, now: Instant) -> Option<Duration> {
        if let Some(until) = self.empty.get(&desk).filter(|t| **t > now) {
            return Some(*until - now);
        }
        while self.spent.front().is_some_and(|s| s.0 + MINUTE <= now) {
            self.spent.pop_front();
        }
        let sum = |graph: bool| -> Duration {
            let counted = self.spent.iter().filter(|s| !graph || s.2 == Desk::Graph);
            counted.map(|s| s.1).sum()
        };
        let much = sum(false) >= ALL_TIME || (desk == Desk::Graph && sum(true) >= GRAPH_TIME);
        let first = self.spent.front().filter(|_| much)?;
        Some(first.0 + MINUTE - now)
    }
}

pub struct GitHub {
    network: Arc<dyn Network>,
    token: String,
    pace: Mutex<Pace>,
}

const SIGHTING: &str = "fragment S on Repository{id databaseId nameWithOwner isArchived pushedAt \
    releases(first:1,orderBy:{field:CREATED_AT,direction:DESC}){nodes{publishedAt createdAt}}}";

const DETAILS: &str = "query($ids:[ID!]!){nodes(ids:$ids){...on Repository{databaseId \
    nameWithOwner description isArchived stargazerCount licenseInfo{spdxId} \
    repositoryTopics(first:20){nodes{topic{name}}} parent{nameWithOwner} \
    manifest:object(expression:\"HEAD:recomplauncher.json\"){...on Blob{text}} \
    releases(first:4,orderBy:{field:CREATED_AT,direction:DESC}){nodes{tagName isPrerelease \
    isDraft publishedAt releaseAssets(first:50){nodes{name size digest downloadUrl}}}}}}}";

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn sha256(digest: &Value) -> String {
    let digest = digest.as_str().and_then(|d| d.strip_prefix("sha256:"));
    let sound = |d: &&str| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit());
    digest.filter(sound).unwrap_or_default().to_lowercase()
}

impl GitHub {
    /// Without a token GitHub only answers a few plain questions an hour.
    pub fn new(network: Arc<dyn Network>, token: String) -> Self {
        Self {
            network,
            token,
            pace: Mutex::default(),
        }
    }

    pub fn signed_in(&self) -> bool {
        !self.token.is_empty()
    }

    /// Where the time went so far, one line for each kind of question.
    pub fn usage(&self) -> Vec<String> {
        let pace = self.pace.lock().unwrap_or_else(|e| e.into_inner());
        let lines = pace.usage.iter().map(|(desk, u)| {
            let (took, held) = (u.took.as_secs_f32(), u.held.as_secs_f32());
            format!(
                "{desk:?}: {} asked, {took:.0} s answering, {held:.0} s held back",
                u.asked
            )
        });
        lines.collect()
    }

    /// Wait for a turn, ask, and remember what it took.
    async fn paced(
        &self,
        path: &str,
        post: Option<String>,
    ) -> Result<Result<Value, Later>, Trouble> {
        let desk = match path {
            "graphql" => Desk::Graph,
            _ if path.starts_with("search/code") => Desk::Code,
            _ if path.starts_with("search/") => Desk::Search,
            _ => Desk::Other,
        };
        let pace = || self.pace.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let hold = pace().hold(desk, Instant::now());
            match hold {
                Some(hold) if hold > Duration::from_secs(PATIENCE) => {
                    return Err(Trouble::Other(LIMITED.into()));
                }
                Some(hold) => {
                    pace().usage.entry(desk).or_default().held += hold;
                    tokio::time::sleep(hold).await;
                }
                None => break,
            }
        }
        let began = Instant::now();
        let (answer, empty) = self.once(path, post).await?;
        let now = Instant::now();
        let mut pace = pace();
        pace.spent.push_back((now, now - began, desk));
        let usage = pace.usage.entry(desk).or_default();
        usage.asked += 1;
        usage.took += now - began;
        let mut close = |desk, seconds| {
            let until = now + Duration::from_secs(seconds + 1);
            pace.empty.insert(desk, until);
        };
        if let Some(seconds) = empty {
            close(desk, seconds);
        }
        if let Err(Later::Spent(seconds)) = &answer {
            log::debug!("nothing left for {desk:?} for {seconds} s");
            close(desk, *seconds);
        }
        if let Err(Later::Wait(seconds)) = &answer {
            // Asked to slow down, so nothing goes out for that long.
            log::debug!("GitHub asks to wait {seconds} s ({desk:?})");
            for desk in [Desk::Graph, Desk::Code, Desk::Search, Desk::Other] {
                close(desk, *seconds);
            }
        }
        Ok(answer)
    }

    /// The answer, and when this was the last one for now, for how long.
    async fn once(
        &self,
        path: &str,
        post: Option<String>,
    ) -> Result<(Result<Value, Later>, Option<u64>), Trouble> {
        let other = |why: String| Trouble::Other(why);
        let url = Url::parse(&format!("{API}/{path}")).map_err(|e| other(e.to_string()))?;
        let mut headers = vec![
            ("accept", "application/vnd.github+json".to_owned()),
            ("x-github-api-version", "2022-11-28".to_owned()),
        ];
        if self.signed_in() {
            headers.push(("authorization", format!("Bearer {}", self.token)));
        }
        let request = Request {
            url,
            headers,
            redirects: false,
            send: post.map(|text| Sent::json("POST", text)),
        };
        let mut reply = match self.network.get(request).await {
            Ok(reply) => reply,
            Err(why) => return Ok((Err(Later::Broken(why)), None)),
        };
        match reply.status {
            200 => {}
            401 => return Err(Trouble::SignIn),
            // Not every token may search code. Asking again changes nothing.
            403 if reply.wait.is_none() && path.starts_with("search/code") => {
                return Err(other("GitHub does not let this token search code.".into()));
            }
            403 | 429 => {
                let wait = reply.wait.unwrap_or(60);
                let later = match reply.spent {
                    true => Later::Spent(wait),
                    false => Later::Wait(wait),
                };
                return Ok((Err(later), None));
            }
            // Moved, gone or blocked. One such project must not end a search.
            301 | 302 | 307 | 308 | 404 | 410 | 451 => return Ok((Ok(Value::Null), None)),
            // The search gives up on a hard question. It may manage later.
            500..=599 => return Ok((Err(Later::Wait(5)), None)),
            status => return Err(other(format!("GitHub answered with an error ({status})."))),
        }
        let mut bytes = Vec::new();
        while let Some(piece) = reply.body.recv().await {
            match piece {
                Ok(piece) => bytes.extend(piece),
                Err(why) => return Ok((Err(Later::Broken(why)), None)),
            }
            if bytes.len() > LIMIT {
                return Err(other("GitHub sent more than Rift accepts.".into()));
            }
        }
        let value: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let limited = list(&value["errors"]).any(|e| e["type"] == "RATE_LIMITED");
        Ok(if limited {
            (Err(Later::Spent(reply.wait.unwrap_or(60))), None)
        } else {
            (Ok(value), reply.wait)
        })
    }

    async fn ask(&self, path: &str, post: Option<Value>) -> Result<Value, Trouble> {
        let post = post.map(|p| p.to_string());
        let mut pauses = PAUSES.into_iter();
        loop {
            let (pause, why) = match self.paced(path, post.clone()).await? {
                Ok(value) => return Ok(value),
                Err(Later::Wait(wait) | Later::Spent(wait)) => {
                    (pauses.next().map(|_| wait + 1), LIMITED.into())
                }
                Err(Later::Broken(why)) => (pauses.next(), explain(why, "GitHub")),
            };
            match pause {
                Some(pause) if pause <= PATIENCE => {
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                }
                _ => return Err(Trouble::Other(why)),
            }
        }
    }

    async fn graph(&self, query: &str, variables: Value) -> Result<Value, Trouble> {
        Ok(self.graph_with_errors(query, variables).await?.0)
    }

    async fn graph_with_errors(
        &self,
        query: &str,
        variables: Value,
    ) -> Result<(Value, Value), Trouble> {
        let body = json!({ "query": query, "variables": variables });
        let mut answer = self.ask("graphql", Some(body)).await?;
        match answer["data"].take() {
            Value::Null => {
                let why = text(&answer["errors"][0]["message"]);
                Err(Trouble::Other(format!("GitHub could not answer: {why}")))
            }
            data => Ok((data, answer["errors"].take())),
        }
    }

    /// One page of repositories, best match first. At most 1000 can be seen.
    pub async fn search(&self, words: &str, page: u32) -> Result<Page, Trouble> {
        let words: String = url::form_urlencoded::byte_serialize(words.as_bytes()).collect();
        let path = format!("search/repositories?q={words}&per_page=100&page={page}");
        let answer = self.ask(&path, None).await?;
        let all = list(&answer["items"]);
        Ok(Page {
            total: answer["total_count"].as_u64().unwrap_or(0),
            found: all.filter_map(hit).collect(),
        })
    }

    /// Repositories with a setup file, whatever they are called.
    pub async fn with_manifest(&self, page: u32) -> Result<Vec<String>, Trouble> {
        let path = format!(
            "search/code?q=filename%3Arecomplauncher.json+path%3A%2F&per_page=100&page={page}"
        );
        let answer = self.ask(&path, None).await?;
        let names = list(&answer["items"]).map(|i| text(&i["repository"]["node_id"]));
        Ok(names.filter(|n| !n.is_empty()).collect())
    }

    /// Look again at repositories that are known. Also which of them GitHub
    /// says do not exist, or not for everyone. Just missing is not enough.
    pub async fn sight(&self, nodes: &[String]) -> Result<(Vec<Sighting>, Vec<String>), Trouble> {
        let query = format!("query($ids:[ID!]!){{nodes(ids:$ids){{...S}}}} {SIGHTING}");
        let ids = json!({ "ids": nodes });
        let (data, errors) = self.graph_with_errors(&query, ids).await?;
        let gone = list(&errors)
            .filter(|e| e["type"] == "NOT_FOUND" && e["path"][0] == "nodes")
            .filter_map(|e| nodes.get(e["path"][1].as_u64()? as usize).cloned());
        let found = list(&data["nodes"]).filter_map(sighting).collect();
        Ok((found, gone.collect()))
    }

    /// Everything about these.
    pub async fn details(&self, nodes: &[String]) -> Result<Vec<Repository>, Trouble> {
        let data = self.graph(DETAILS, json!({ "ids": nodes })).await?;
        Ok(list(&data["nodes"]).filter_map(from_graph).collect())
    }

    /// How often the files of these were downloaded, and whether they have
    /// more releases than that. One that GitHub does not know is left out.
    pub async fn downloads(&self, names: &[String]) -> Result<Vec<(String, u64, bool)>, Trouble> {
        let sum = |files: &Value, field: &str| -> u64 {
            list(files).filter_map(|f| f[field].as_u64()).sum()
        };
        let mut found = Vec::new();
        if !self.signed_in() {
            for name in names {
                let path = format!("repos/{name}/releases?per_page=100");
                let answer = self.ask(&path, None).await?;
                if let Some(all) = answer.as_array() {
                    let each = all.iter().map(|r| sum(&r["assets"], "download_count"));
                    found.push((name.clone(), each.sum(), all.len() == 100));
                }
            }
            return Ok(found);
        }
        let parts = names.iter().enumerate().filter_map(|(i, name)| {
            let (owner, name) = name.split_once('/')?;
            // As JSON, so that nothing in a name can end the text.
            Some(format!(
                "r{i}:repository(owner:{},name:{}){{releases(first:100){{totalCount \
                 nodes{{releaseAssets(first:50){{nodes{{downloadCount}}}}}}}}}}",
                json!(owner),
                json!(name)
            ))
        });
        let query = format!("query{{{}}}", parts.collect::<String>());
        let data = self.graph(&query, json!({})).await?;
        for (i, name) in names.iter().enumerate() {
            let releases = &data[format!("r{i}")]["releases"];
            if let Some(total) = releases["totalCount"].as_u64() {
                let each = list(&releases["nodes"])
                    .map(|r| sum(&r["releaseAssets"]["nodes"], "downloadCount"));
                found.push((name.clone(), each.sum(), total > 100));
            }
        }
        Ok(found)
    }

    // ── without signing in ───────────────────────────────────────────

    /// Resolve catalogue hints through GitHub. Never trust metadata or
    /// download URLs supplied by a list.
    pub(super) async fn public(&self, name: &str) -> Result<Option<Repository>, Trouble> {
        let item = self.ask(&format!("repos/{name}"), None).await?;
        Ok(from_rest(&item)
            .filter(|r| item["private"] == false && r.name.eq_ignore_ascii_case(name)))
    }

    /// Fill in the releases and the setup file of one repository.
    pub async fn complete(&self, repository: &mut Repository) -> Result<(), Trouble> {
        let name = repository.name.clone();
        let path = format!("repos/{name}/releases?per_page=4");
        let manifest = async {
            let source =
                format!("https://raw.githubusercontent.com/{name}/HEAD/recomplauncher.json");
            let url = Url::parse(&source).ok()?;
            let limit = super::manifest::LIMIT as usize;
            let wait = Duration::from_secs(30);
            match crate::network::ask(&*self.network, url, vec![], limit, wait).await {
                Ok((200, bytes)) => String::from_utf8(bytes).ok(),
                Ok((404, _)) => None,
                _ => repository.manifest.clone(),
            }
        };
        let (releases, setup) = tokio::join!(self.ask(&path, None), manifest);
        let releases = releases?;
        repository.manifest = setup;
        repository.releases = list(&releases)
            .filter(|r| r["draft"] != true)
            .map(|r| Release {
                tag: text(&r["tag_name"]),
                published: text(&r["published_at"]),
                test: r["prerelease"] == true,
                files: list(&r["assets"])
                    .map(|a| File {
                        name: text(&a["name"]),
                        size: a["size"].as_u64().unwrap_or(0),
                        sha256: sha256(&a["digest"]),
                        url: text(&a["browser_download_url"]),
                    })
                    .collect(),
            })
            .collect();
        Ok(())
    }
}

fn sighting(node: &Value) -> Option<Sighting> {
    let release = &node["releases"]["nodes"][0];
    let released = match &release["publishedAt"] {
        Value::Null => &release["createdAt"],
        time => time,
    };
    Some(Sighting {
        node: text(&node["id"]),
        id: node["databaseId"].as_u64()?,
        name: text(&node["nameWithOwner"]),
        // A manifest edit or archival can change compatibility even if
        // the latest release is the same. Empty still means no release.
        released: if released.is_null() {
            String::new()
        } else {
            format!(
                "{}|{}|{}|{}",
                text(released),
                node["isArchived"] == true,
                text(&node["pushedAt"]),
                text(&node["nameWithOwner"])
            )
        },
    })
}

fn from_graph(node: &Value) -> Option<Repository> {
    Some(Repository {
        id: node["databaseId"].as_u64()?,
        name: text(&node["nameWithOwner"]),
        about: text(&node["description"]),
        topics: list(&node["repositoryTopics"]["nodes"])
            .map(|t| text(&t["topic"]["name"]))
            .collect(),
        fork_of: text(&node["parent"]["nameWithOwner"]),
        archived: node["isArchived"] == true,
        stars: node["stargazerCount"].as_u64().unwrap_or(0) as u32,
        licence: text(&node["licenseInfo"]["spdxId"]),
        manifest: node["manifest"]["text"].as_str().map(Into::into),
        releases: list(&node["releases"]["nodes"])
            .filter(|r| r["isDraft"] != true)
            .map(|r| Release {
                tag: text(&r["tagName"]),
                published: text(&r["publishedAt"]),
                test: r["isPrerelease"] == true,
                files: list(&r["releaseAssets"]["nodes"])
                    .map(|a| File {
                        name: text(&a["name"]),
                        size: a["size"].as_u64().unwrap_or(0),
                        sha256: sha256(&a["digest"]),
                        url: text(&a["downloadUrl"]),
                    })
                    .collect(),
            })
            .collect(),
    })
}

fn hit(item: &Value) -> Option<Hit> {
    // A new fork takes over when the original was last changed.
    let untouched =
        item["fork"] == true && item["pushed_at"].as_str()? <= item["created_at"].as_str()?;
    Some(Hit {
        node: text(&item["node_id"]),
        untouched,
        repository: from_rest(item)?,
    })
}

fn from_rest(item: &Value) -> Option<Repository> {
    Some(Repository {
        id: item["id"].as_u64()?,
        name: text(&item["full_name"]),
        about: text(&item["description"]),
        topics: list(&item["topics"]).map(text).collect(),
        archived: item["archived"] == true,
        stars: item["stargazers_count"].as_u64().unwrap_or(0) as u32,
        licence: text(&item["license"]["spdx_id"]),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::network::{Answer, Reply};

    /// Breaks this often before it answers.
    struct Shaky(usize, AtomicUsize);

    impl Network for Shaky {
        fn get(&self, _: Request) -> Answer<'_> {
            Box::pin(async move {
                let asked = self.1.fetch_add(1, Ordering::Relaxed);
                if asked < self.0 && asked.is_multiple_of(2) {
                    return Err(Failure::TimedOut);
                }
                let (sender, body) = tokio::sync::mpsc::channel(1);
                let piece = if asked < self.0 {
                    Err(Failure::Unreachable)
                } else {
                    Ok(b"{\"items\":[]}".to_vec())
                };
                sender.send(piece).await.unwrap();
                Ok(Reply {
                    status: 200,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    #[test]
    fn side_by_side_requests_stay_within_the_limits() {
        let mut pace = Pace::default();
        let now = Instant::now();
        let seconds = Duration::from_secs;
        pace.spent.push_back((now, seconds(56), Desk::Graph));
        // GraphQL had its share, a search may still go out.
        let later = now + seconds(20);
        assert_eq!(pace.hold(Desk::Graph, later), Some(seconds(40)));
        assert_eq!(pace.hold(Desk::Search, later), None);
        pace.spent.push_back((later, seconds(30), Desk::Search));
        assert_eq!(pace.hold(Desk::Search, later), Some(seconds(40)));
        assert_eq!(pace.hold(Desk::Search, now + seconds(60)), None);
        // The last of its searches was used.
        pace.empty.insert(Desk::Search, now + seconds(90));
        assert_eq!(
            pace.hold(Desk::Search, now + seconds(80)),
            Some(seconds(10))
        );
        assert_eq!(pace.hold(Desk::Other, now + seconds(80)), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_broken_connection_is_tried_again() {
        for (breaks, works) in [(3, true), (4, false)] {
            let network = Arc::new(Shaky(breaks, AtomicUsize::new(0)));
            let github = GitHub::new(network.clone(), String::new());
            let answer = github.search("recomp", 1).await;
            assert_eq!(answer.is_ok(), works);
            assert_eq!(network.1.load(Ordering::Relaxed), 4);
            if let Err(why) = answer {
                assert_eq!(why.text(), explain(Failure::Unreachable, "GitHub"));
            }
        }
    }

    /// Says 403 to everything, with what the headers say about waiting.
    struct Refusing(Option<u64>, AtomicUsize, bool);

    impl Network for Refusing {
        fn get(&self, _: Request) -> Answer<'_> {
            Box::pin(async move {
                self.1.fetch_add(1, Ordering::Relaxed);
                let (_, body) = tokio::sync::mpsc::channel(1);
                Ok(Reply {
                    status: 403,
                    wait: self.0,
                    spent: self.2,
                    body,
                })
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_code_search_holds_nothing_up() {
        for (wait, asked) in [(None, 1), (Some(5), 4)] {
            let network = Arc::new(Refusing(wait, AtomicUsize::new(0), false));
            let github = GitHub::new(network.clone(), "token".into());
            assert!(github.with_manifest(1).await.is_err());
            assert_eq!(network.1.load(Ordering::Relaxed), asked);
            let free = github.pace.lock().unwrap().empty.is_empty();
            assert_eq!(free, wait.is_none());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn one_used_allowance_leaves_the_others() {
        for (spent, closed) in [(true, 1), (false, 4)] {
            let network = Refusing(Some(5), AtomicUsize::new(0), spent);
            let github = GitHub::new(Arc::new(network), "token".into());
            assert!(github.search("recomp", 1).await.is_err());
            assert_eq!(github.pace.lock().unwrap().empty.len(), closed);
        }
    }
}
