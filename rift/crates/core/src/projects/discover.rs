//! One look through GitHub. Everything found so far is kept when it is cut
//! short, and the next one goes on from there.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Days, NaiveDate, Utc};

use tokio::sync::mpsc;
use tokio::time::timeout;

use super::classify::{Kind, classify, speaks_of_a_port};
use super::github::{GitHub, Hit, Repository, Trouble};
use super::index::{Index, Seen};

/// What native projects are called and how they describe themselves. These are
/// words, not projects: whoever publishes something new is found by them too.
///
/// Related words are asked for together, so a project that has several of them
/// is shown once. GitHub also finds other forms of a word.
const WORDS: [&str; 38] = [
    HINT,
    "recomp OR recompiled OR recompilation in:name,description",
    "\"static recompilation\" in:readme",
    "\"pc port\" OR \"native port\" OR \"source port\" OR \"native pc\" in:name,description",
    "\"native windows\" game in:name,description",
    "\"native linux\" game in:name,description",
    "\"bring your own\" game in:description",
    "\"game files\" native in:description",
    "\"game data\" native in:description",
    "\"original game\" port in:description",
    "\"game engine\" reimplementation in:name,description",
    "\"game engine\" recreation in:name,description",
    "\"open source\" game remake in:name,description",
    "\"open source\" \"classic game\" in:description",
    "unofficial game port in:name,description",
    "decompilation port in:name,description",
    "topic:recomp",
    "topic:recompilation",
    "topic:static-recompilation",
    "topic:decompilation",
    "topic:reverse-engineering topic:game",
    "topic:pc-port",
    "topic:native-port",
    "topic:source-port",
    "topic:game-port",
    "topic:n64recomp",
    "topic:game-engine-recreation",
    "topic:engine-recreation",
    "topic:game-remake",
    // Not everything that is taken apart is a game.
    "decomp in:name NOT decomposition NOT decompose NOT decompiler NOT decompress",
    "\"re-implementation\" game in:description",
    "\"modern systems\" game in:description",
    "\"modern operating systems\" game in:description",
    // Forks are left out unless one asks for them, and many go their own way.
    // They come last: there are many, and most have nothing of their own.
    "recomplauncher in:readme fork:only",
    "recomp OR recompiled OR recompilation in:name fork:only",
    "recomp OR recompiled OR recompilation in:description fork:only",
    "\"pc port\" OR \"native port\" OR \"source port\" in:name,description fork:only",
    "\"bring your own\" game in:description fork:only",
];
/// Who names a launcher for such projects has made one, or works with them.
const HINT: &str = "recomplauncher in:readme";
/// Kept among the searches: the one for setup files.
const FILES: &str = "filename:recomplauncher.json";
/// GitHub shows no more than this of one search.
const DEEPEST: u64 = 1000;
/// Before GitHub there was nothing.
const FIRST_DAY: &str = "2008-01-01";
/// How many are asked about at once.
const SIGHT: usize = 100;
/// Seconds after which a run that was cut short begins anew.
const STALE: i64 = 2 * 24 * 60 * 60;
const TOPICS: usize = 12;
/// A topic with more repositories than this is about something wider.
const BROAD: u64 = 3000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    pub searches: usize,
    pub done: usize,
    pub looked_at: usize,
    pub found: usize,
}

pub struct Run<'a> {
    pub github: &'a GitHub,
    pub index: &'a mut Index,
    /// Told now and then how far it is. `false` ends the run.
    pub report: &'a mut (dyn FnMut(&Tally) -> bool + Send),
    pub tally: Tally,
    seen: HashMap<u64, Seen>,
    /// Drop what GitHub says is gone. Your own list keeps what you installed.
    pub forgets: bool,
    /// When this run began, or the one it goes on with.
    since: i64,
}

struct Search {
    words: String,
    /// Finding more than this says that it is about something else.
    most: u64,
    reach: Reach,
}

/// Which of the repositories a search finds are looked at more closely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// All, and the search itself speaks for them.
    Hinted,
    All,
    /// Those whose own words speak of a port. No others would be accepted.
    Spoken,
}

impl Reach {
    fn wants(self, hit: &Hit) -> bool {
        !hit.untouched && (self != Self::Spoken || speaks_of_a_port(&hit.repository))
    }
}

enum News {
    Found(Reach, Vec<Hit>),
    /// Nothing more from this search, which is complete up to then.
    Done(String, Option<i64>),
    Trouble(Trouble),
}

/// Send every page of a search. Says up to when it is complete, or nothing
/// when it finds too much.
async fn pages(
    github: &GitHub,
    search: &Search,
    last: Option<i64>,
    sender: &mpsc::Sender<News>,
) -> Result<Option<i64>, Trouble> {
    let began = Utc::now();
    let words = &search.words;
    let since = last.and_then(|t| DateTime::from_timestamp(t, 0));
    let words = match since {
        Some(time) => format!("{words} pushed:>={}", (time - Days::new(1)).format("%F")),
        None => words.clone(),
    };
    let first: NaiveDate = FIRST_DAY.parse().expect("a date");
    let mut spans = vec![(first, began.date_naive() + Days::new(1))];
    let mut whole = true;
    while let Some((from, to)) = spans.pop() {
        let query = format!("{words} created:{from}..{to}");
        for number in 1.. {
            let page = github.search(&query, number).await?;
            if whole && page.total > search.most {
                return Ok(None);
            }
            whole = false;
            // Too much to be shown: look at each half of the time.
            let days = (to - from).num_days();
            if number == 1 && page.total > DEEPEST && days > 0 {
                let middle = from + Days::new(days as u64 / 2);
                spans.push((from, middle));
                spans.push((middle + Days::new(1), to));
                break;
            }
            let more = u64::from(number) * 100 < page.total.min(DEEPEST) && !page.found.is_empty();
            if sender
                .send(News::Found(search.reach, page.found))
                .await
                .is_err()
            {
                return Err(Trouble::Other("The search was stopped.".into()));
            }
            if !more {
                break;
            }
        }
    }
    Ok(Some(began.timestamp()))
}

fn stored(e: rusqlite::Error) -> Trouble {
    Trouble::Other(format!("Could not save what was found: {e}"))
}

/// Topics that projects with a setup file use and hardly anything else does.
fn learned(projects: &[Repository]) -> Vec<String> {
    let mut counts = BTreeMap::<&str, usize>::new();
    let described = projects.iter().filter(|p| p.manifest.is_some());
    for topic in described.flat_map(|p| &p.topics) {
        *counts.entry(topic).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().filter(|(_, n)| *n >= 5).collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let topics = counts.into_iter().map(|(t, _)| format!("topic:{t}"));
    let topics = topics.filter(|t| !WORDS.contains(&t.as_str()));
    topics.take(TOPICS).collect()
}

/// Who has made two usually makes a third.
fn makers(projects: &[Repository]) -> Vec<String> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for project in projects {
        let owner = project.name.split('/').next().unwrap_or_default();
        *counts.entry(owner).or_default() += 1;
    }
    let makers: Vec<_> = counts.into_iter().filter(|(_, n)| *n >= 2).collect();
    // A search may name several, but not many.
    let names = makers.iter().map(|(name, _)| format!("user:{name}"));
    names
        .collect::<Vec<_>>()
        .chunks(5)
        .map(|c| c.join(" "))
        .collect()
}

impl<'a> Run<'a> {
    pub fn new(
        github: &'a GitHub,
        index: &'a mut Index,
        report: &'a mut (dyn FnMut(&Tally) -> bool + Send),
    ) -> Result<Self, Trouble> {
        let seen = index.seen().map_err(stored)?;
        Ok(Self {
            github,
            index,
            report,
            tally: Tally::default(),
            seen,
            forgets: false,
            since: 0,
        })
    }

    fn go_on(&mut self) -> bool {
        (self.report)(&self.tally)
    }

    /// Look everywhere. `false` when it was told to stop.
    pub async fn everywhere(&mut self) -> Result<bool, Trouble> {
        let now = Utc::now().timestamp();
        // One that was cut short goes on, unless too much can have changed.
        let unfinished = self.index.unfinished().map_err(stored)?;
        self.since = match unfinished.filter(|began| now - began < STALE) {
            Some(began) => began,
            None => {
                self.index.begin(now).map_err(stored)?;
                self.seen.values_mut().for_each(|s| s.checked = 0);
                now
            }
        };
        self.tally.found = self.seen.values().filter(|s| s.accepted).count();
        self.tally.searches = WORDS.len() + 2;
        if !self.revisit().await? {
            return Ok(false);
        }
        self.tally.done += 1;
        let words = WORDS.iter().map(|w| Search {
            words: w.to_string(),
            most: u64::MAX,
            reach: match w.starts_with(HINT) {
                true => Reach::Hinted,
                false => Reach::Spoken,
            },
        });
        if !self.search(words.collect()).await? {
            return Ok(false);
        }
        // GitHub allows few of these and can ask for minutes of patience, so
        // the rest does not wait for it.
        if !self.described().await? {
            return Ok(false);
        }
        self.tally.done += 1;
        // What was found says where else to look.
        let known = self.index.accepted().map_err(stored)?;
        let topics = learned(&known).into_iter().map(|words| Search {
            words,
            most: BROAD,
            reach: Reach::Spoken,
        });
        let makers = makers(&known).into_iter().map(|words| Search {
            words,
            most: u64::MAX,
            reach: Reach::All,
        });
        let more: Vec<_> = topics.chain(makers).collect();
        self.tally.searches += more.len();
        if !self.search(more).await? {
            return Ok(false);
        }
        self.index.finish().map_err(stored)?;
        Ok(self.go_on())
    }

    /// Asked about in this run already.
    fn fresh(&self, id: u64) -> bool {
        self.seen.get(&id).is_some_and(|s| s.checked > 0)
    }

    /// A new release does not always come with a push, so ask.
    async fn revisit(&mut self) -> Result<bool, Trouble> {
        let known = self
            .seen
            .iter()
            .filter(|(id, s)| s.accepted && !s.node.is_empty() && !self.fresh(**id));
        let nodes: Vec<String> = known.map(|(_, s)| s.node.clone()).collect();
        for some in nodes.chunks(SIGHT) {
            if !self.go_on() {
                return Ok(false);
            }
            self.look_at(some, false).await?;
        }
        Ok(true)
    }

    async fn described(&mut self) -> Result<bool, Trouble> {
        let last = self.index.searched(FILES).map_err(stored)?;
        if last.is_some_and(|t| t >= self.since) {
            return Ok(true);
        }
        let whole = self.described_pages().await?;
        if whole {
            let now = Utc::now().timestamp();
            self.index.set_searched(FILES, now).map_err(stored)?;
        }
        Ok(whole)
    }

    async fn described_pages(&mut self) -> Result<bool, Trouble> {
        let known = |run: &Self| -> HashSet<String> {
            let fresh = run.seen.values().filter(|s| s.checked > 0);
            fresh.map(|s| s.node.clone()).collect()
        };
        for page in 1..=10 {
            if !self.go_on() {
                return Ok(false);
            }
            // Not every token may search code. The rest finds most of it.
            let mut nodes = match self.github.with_manifest(page).await {
                Err(Trouble::Other(why)) => {
                    log::warn!("{why}");
                    return Ok(true);
                }
                nodes => nodes?,
            };
            let last = nodes.len() < 100;
            let known = known(self);
            nodes.retain(|n| !known.contains(n));
            self.look_at(&nodes, false).await?;
            if last {
                break;
            }
        }
        Ok(true)
    }

    /// Everything these have to show, or what is new since the last time.
    /// Pages are fetched while others are read more closely.
    async fn search(&mut self, all: Vec<Search>) -> Result<bool, Trouble> {
        let mut waiting = VecDeque::new();
        for search in all {
            let last = self.index.searched(&search.words).map_err(stored)?;
            if last.is_some_and(|t| t >= self.since) {
                self.tally.done += 1;
            } else {
                waiting.push_back((search, last));
            }
        }
        let github = self.github;
        let waiting = Mutex::new(waiting);
        let next = || waiting.lock().ok()?.pop_front();
        let (sender, mut found) = mpsc::channel(8);
        let lane = |sender: mpsc::Sender<_>| async move {
            while let Some((search, last)) = next() {
                let heard = pages(github, &search, last, &sender).await;
                let failed = heard.is_err();
                let news = match heard {
                    Ok(until) => News::Done(search.words, until),
                    Err(trouble) => News::Trouble(trouble),
                };
                if sender.send(news).await.is_err() || failed {
                    return;
                }
            }
        };
        let lanes = async {
            tokio::join!(lane(sender.clone()), lane(sender));
            std::future::pending::<()>().await;
        };
        tokio::select! {
            whole = self.read(&mut found) => whole,
            () = lanes => unreachable!("it waits forever"),
        }
    }

    /// Take in what the searches found, until there is no more.
    async fn read(&mut self, found: &mut mpsc::Receiver<News>) -> Result<bool, Trouble> {
        let mut wanted: Vec<(Reach, String)> = Vec::new();
        let mut asked = HashSet::new();
        let mut done = Vec::new();
        let mut trouble = None;
        let mut open = true;
        loop {
            if !self.go_on() {
                return Ok(false);
            }
            let enough = wanted.len() >= SIGHT;
            if open && !enough && trouble.is_none() {
                // Look up now and then to see whether to stop.
                match timeout(Duration::from_secs(1), found.recv()).await {
                    Ok(Some(News::Found(reach, hits))) => {
                        for hit in hits {
                            let id = hit.repository.id;
                            let known = self.seen.get(&id).is_some_and(|s| s.accepted);
                            let worth = known || reach.wants(&hit);
                            if worth && !self.fresh(id) && asked.insert(id) {
                                wanted.push((reach, hit.node));
                            }
                        }
                    }
                    Ok(Some(News::Done(words, until))) => done.push((words, until)),
                    Ok(Some(News::Trouble(why))) => trouble = Some(why),
                    Ok(None) => open = false,
                    Err(_) => {}
                }
                // A search counts as done only with all of it taken in.
                if done.is_empty() && open && trouble.is_none() {
                    continue;
                }
            }
            for hinted in [true, false] {
                let nodes = wanted.iter().filter(|w| (w.0 == Reach::Hinted) == hinted);
                let nodes: Vec<_> = nodes.map(|w| w.1.clone()).collect();
                for some in nodes.chunks(SIGHT) {
                    self.look_at(some, hinted).await?;
                }
            }
            wanted.clear();
            asked.clear();
            for (words, until) in done.drain(..) {
                if let Some(until) = until {
                    self.index.set_searched(&words, until).map_err(stored)?;
                }
                self.tally.done += 1;
            }
            if let Some(why) = trouble {
                return Err(why);
            }
            if !open {
                return Ok(true);
            }
        }
    }

    fn forget(&mut self, gone: &[String], now: i64) -> Result<(), Trouble> {
        let gone: HashSet<_> = gone.iter().collect();
        let mut entries = Vec::new();
        for (id, seen) in &mut self.seen {
            if seen.accepted && gone.contains(&seen.node) {
                seen.accepted = false;
                seen.released.clear();
                seen.checked = now;
                entries.push((*id, seen.clone(), None));
            }
        }
        self.tally.found -= entries.len();
        self.index.store(&entries).map_err(stored)
    }

    /// See what these released, and read more about the new and changed ones.
    async fn look_at(&mut self, nodes: &[String], hinted: bool) -> Result<(), Trouble> {
        if nodes.is_empty() {
            return Ok(());
        }
        let (found, gone) = self.github.sight(nodes).await?;
        let now = Utc::now().timestamp();
        if self.forgets {
            self.forget(&gone, now)?;
        }
        let mut unique = HashSet::new();
        let mut same = Vec::new();
        let mut rest = Vec::new();
        let mut wanted = Vec::new();
        for one in found {
            if !unique.insert(one.id) {
                continue;
            }
            if let Some(seen) = self.seen.get_mut(&one.id)
                && seen.released == one.released
            {
                seen.checked = now;
                same.push(one.id);
                continue;
            }
            self.tally.looked_at += 1;
            if one.released.is_empty() {
                rest.push(one); // nothing to install
            } else {
                wanted.push(one);
            }
        }
        self.index.unchanged(&same, now).map_err(stored)?;
        let mut whole = HashMap::new();
        for some in wanted.chunks(50) {
            let nodes: Vec<_> = some.iter().map(|s| s.node.clone()).collect();
            let details = self.github.details(&nodes).await?;
            whole.extend(details.into_iter().map(|r| (r.id, r)));
        }
        let mut entries = Vec::new();
        for one in rest.iter().chain(&wanted) {
            let repository = whole.get(&one.id);
            let before = self.seen.get(&one.id).is_some_and(|s| s.accepted);
            let kind: Option<Kind> = repository.and_then(|r| classify(r, hinted || before));
            let seen = Seen {
                node: one.node.clone(),
                released: one.released.clone(),
                accepted: kind.is_some(),
                checked: now,
            };
            self.tally.found += usize::from(seen.accepted);
            self.tally.found -= usize::from(before);
            self.seen.insert(one.id, seen.clone());
            entries.push((one.id, seen, repository.filter(|_| kind.is_some())));
        }
        self.index.store(&entries).map_err(stored)
    }
}

impl Run<'_> {
    /// Look for one game by its title.
    pub async fn title(&mut self, title: &str) -> Result<(), Trouble> {
        for query in about(title) {
            let page = self.github.search(&query, 1).await?;
            let nodes: Vec<_> = page.found.into_iter().map(|h| h.node).collect();
            self.look_at(&nodes, false).await?;
        }
        Ok(())
    }
}

fn about(title: &str) -> [String; 3] {
    let title: String = title.chars().filter(|c| *c != '"').collect();
    ["recomp", "port", "decompilation"]
        .map(|w| format!("\"{title}\" {w} in:name,description,topics"))
}

/// A local list of public GitHub names, or a saved public repository
/// search. Accept names only, even when a catalogue supplies other fields.
pub(super) fn catalogue(bytes: &[u8]) -> Result<Vec<String>, String> {
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let rows = data
        .as_array()
        .or_else(|| data["items"].as_array())
        .ok_or("Expected a list of GitHub repositories.")?;
    let mut unique = HashSet::new();
    let mut names = Vec::new();
    for row in rows {
        let name = row
            .as_str()
            .or_else(|| row["full_name"].as_str())
            .unwrap_or_default();
        let valid = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        if !name
            .split_once('/')
            .is_some_and(|(owner, repo)| valid(owner) && valid(repo))
        {
            return Err("Use public GitHub names in owner/repository form.".into());
        }
        if unique.insert(name.to_ascii_lowercase()) {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

/// Bounded per refresh, including unknown entries. Look up each public
/// repository before applying the normal release and manifest checks.
pub(super) async fn listed(
    github: &GitHub,
    index: &mut Index,
    names: &[String],
) -> Result<(), Trouble> {
    let now = Utc::now().timestamp();
    let mut ordered = Vec::new();
    for name in names {
        let key = format!("catalogue:{}", name.to_ascii_lowercase());
        let last = index.searched(&key).map_err(stored)?;
        if last.is_none_or(|t| now - t >= 86400) {
            ordered.push((last, name, key));
        }
    }
    ordered.sort_by_key(|(last, _, _)| *last);
    for (_, name, key) in ordered.into_iter().take(10) {
        if let Some(mut repo) = github.public(name).await? {
            github.complete(&mut repo).await?;
            keep(index, &repo)?;
        }
        index.set_searched(&key, now).map_err(stored)?;
    }
    Ok(())
}

/// What can be asked without signing in: a few searches, and a closer look at
/// no more than `most` of what `wanted` picks.
pub async fn plainly(
    github: &GitHub,
    index: &mut Index,
    title: Option<&str>,
    most: usize,
    wanted: &(dyn Fn(&Repository) -> bool + Sync),
) -> Result<usize, Trouble> {
    let queries: Vec<String> = match title {
        Some(title) => about(title).into(),
        None => WORDS.iter().map(|w| w.to_string()).collect(),
    };
    let seen = index.seen().map_err(stored)?;
    let (mut unique, mut found) = (HashSet::new(), Vec::new());
    for query in queries {
        for repository in github
            .search(&query, 1)
            .await?
            .found
            .into_iter()
            .filter(|h| !h.untouched)
            .map(|h| h.repository)
        {
            if unique.insert(repository.id)
                && seen
                    .get(&repository.id)
                    .is_none_or(|s| Utc::now().timestamp() - s.checked >= STALE)
                && wanted(&repository)
            {
                found.push(repository);
            }
        }
    }
    // New projects first, then the oldest stale ones within the budget.
    found.sort_by_key(|r| seen.get(&r.id).map(|s| s.checked));
    let mut accepted = 0;
    for mut repository in found.into_iter().take(most) {
        github.complete(&mut repository).await?;
        accepted += usize::from(keep(index, &repository)?);
    }
    Ok(accepted)
}

/// Ask about these again, one by one.
pub async fn refresh(
    github: &GitHub,
    index: &mut Index,
    known: Vec<Repository>,
) -> Result<(), Trouble> {
    for mut repository in known {
        github.complete(&mut repository).await?;
        // Nothing at all is more likely a problem than the truth.
        if !repository.releases.is_empty() {
            keep(index, &repository)?;
        }
    }
    Ok(())
}

fn keep(index: &mut Index, repository: &Repository) -> Result<bool, Trouble> {
    let accepted = classify(repository, false).is_some();
    let released = repository.releases.first();
    let seen = Seen {
        // Without one it is looked up again after signing in.
        node: String::new(),
        released: released.map(|r| r.published.clone()).unwrap_or_default(),
        accepted,
        checked: Utc::now().timestamp(),
    };
    let entry = (repository.id, seen, accepted.then_some(repository));
    index.store(&[entry]).map_err(stored)?;
    Ok(accepted)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};

    use super::*;
    use crate::network::{Answer, Network, Reply, Request};

    /// Has 250 projects for one search, and refuses its last page if told so.
    #[derive(Default)]
    struct Many {
        broken: Mutex<bool>,
        asked: Mutex<Vec<String>>,
        gone: Mutex<Option<u64>>,
    }

    const WORD: &str = "topic:recomp ";

    impl Many {
        fn answer(&self, request: &Request) -> Option<Value> {
            let mut asked = self.asked.lock().unwrap();
            let Some(sent) = &request.send else {
                let pairs: HashMap<_, _> = request.url.query_pairs().into_owned().collect();
                let page: u64 = pairs["page"].parse().unwrap();
                if !pairs["q"].starts_with(WORD) {
                    return Some(json!({ "total_count": 0, "items": [] }));
                }
                asked.push(format!("page {page}"));
                if page == 3 && *self.broken.lock().unwrap() {
                    return None;
                }
                let items: Vec<_> = ((page - 1) * 100..(page * 100).min(250))
                    .map(|n| {
                        json!({ "id": n, "node_id": n.to_string(), "full_name": format!("a/{n}"),
                            // One in ten is about something else.
                            "description": if n % 10 == 0 { "A cake" } else { "Star recomp" } })
                    })
                    .collect();
                return Some(json!({ "total_count": 250, "items": items }));
            };
            let post: Value = serde_json::from_slice(&sent.body).unwrap();
            let details = post["query"].as_str().unwrap().contains("releaseAssets");
            let nodes = post["variables"]["ids"].as_array().unwrap();
            let nodes: Vec<_> = nodes
                .iter()
                .map(|id| {
                    let id = id.as_str().unwrap();
                    if !details {
                        asked.push(id.to_owned());
                    }
                    json!({ "id": id, "databaseId": id.parse::<u64>().unwrap(),
                        "nameWithOwner": format!("a/{id}"), "description": "Star recomp",
                        "releases": { "nodes": [{ "tagName": "1", "publishedAt": "2026",
                            "releaseAssets": { "nodes": [{ "name": "star-linux-x64.zip", "size": 9,
                                "downloadUrl": "https://github.com/a/b/releases/download/1/star-linux-x64.zip" }] } }] } })
                })
                .collect();
            let gone = self.gone.lock().unwrap().map(|id| id.to_string());
            let place = nodes
                .iter()
                .position(|n| n["id"].as_str() == gone.as_deref());
            let Some(place) = place else {
                return Some(json!({ "data": { "nodes": nodes } }));
            };
            let mut nodes = nodes;
            nodes[place] = Value::Null;
            let why = json!([{ "type": "NOT_FOUND", "path": ["nodes", place] }]);
            Some(json!({ "data": { "nodes": nodes }, "errors": why }))
        }
    }

    impl Network for Many {
        fn get(&self, request: Request) -> Answer<'_> {
            let answer = self.answer(&request);
            Box::pin(async move {
                let (sender, body) = mpsc::channel(1);
                let status = if answer.is_some() { 200 } else { 400 };
                let bytes = answer.unwrap_or_default().to_string().into_bytes();
                sender.send(Ok(bytes)).await.unwrap();
                Ok(Reply {
                    status,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    #[test]
    fn lists_only_supply_public_repository_names() {
        let saved = br#"{"items":[{"full_name":"me/Game","url":"https://invalid/"},{"full_name":"ME/game"}]}"#;
        assert_eq!(catalogue(saved).unwrap(), ["me/Game"]);
        for invalid in [
            "x/..",
            "a/b?token",
            "https://example.com",
            "a/b/c",
            "/repo",
            "owner/",
        ] {
            assert!(catalogue(json!([invalid]).to_string().as_bytes()).is_err());
        }
    }

    #[tokio::test]
    async fn goes_on_where_it_was_cut_short() {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("index.db")).unwrap();
        let network = Arc::new(Many::default());
        let github = GitHub::new(network.clone(), "x".into());
        let mut report = |_: &Tally| true;
        *network.broken.lock().unwrap() = true;
        let mut run = Run::new(&github, &mut index, &mut report).unwrap();
        let why = run.everywhere().await.unwrap_err();
        assert!(why.text().contains("400"), "{why:?}");
        // What came before the trouble is kept.
        assert_eq!(index.accepted().unwrap().len(), 180);
        assert!(index.unfinished().unwrap().is_some());

        *network.broken.lock().unwrap() = false;
        network.asked.lock().unwrap().clear();
        let mut run = Run::new(&github, &mut index, &mut report).unwrap();
        assert!(run.everywhere().await.unwrap());
        assert_eq!(index.accepted().unwrap().len(), 225);
        assert_eq!(index.unfinished().unwrap(), None);
        // Nothing is asked about twice, nor what cannot be a project.
        let asked = network.asked.lock().unwrap().clone();
        let mut looked_at: Vec<u64> = asked.iter().filter_map(|a| a.parse().ok()).collect();
        looked_at.sort();
        let new: Vec<u64> = (200..250).filter(|n| n % 10 != 0).collect();
        assert_eq!(looked_at, new);
    }

    #[tokio::test]
    async fn forgets_what_is_gone_only_when_told_to() {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("index.db")).unwrap();
        let network = Arc::new(Many::default());
        let github = GitHub::new(network.clone(), "x".into());
        let mut report = |_: &Tally| true;
        for (forgets, left) in [(false, 225), (false, 225), (true, 224)] {
            let mut run = Run::new(&github, &mut index, &mut report).unwrap();
            run.forgets = forgets;
            assert!(run.everywhere().await.unwrap());
            assert_eq!(run.tally.found, left);
            assert_eq!(index.accepted().unwrap().len(), left);
            *network.gone.lock().unwrap() = Some(7);
        }
    }
}
