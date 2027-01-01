//! How often a project was downloaded, what you thought of it, and which one
//! Rift suggests for a game. What others think is in `account::reviews`, and
//! changes no suggestion.

use std::collections::HashMap;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Project;
use super::builds::System;
use super::describe::Maturity;
use super::matching::Evidence;
use crate::state_file;

const DAY: i64 = 24 * 60 * 60;

/// Of every file in every release that was looked at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub downloads: u64,
    /// There are more releases than were counted.
    pub more: bool,
    /// In seconds since 1970.
    pub at: i64,
}

impl Count {
    pub fn is_old(&self) -> bool {
        (Utc::now().timestamp() - self.at).abs() > DAY
    }
}

/// How a project runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Great,
    Problems,
    /// It does not start, or cannot be played.
    Broken,
}

/// What you thought of a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(from = "Stored")]
pub struct Review {
    pub verdict: Outcome,
    pub note: String,
}

/// Earlier it was a score from 0 to 100.
#[derive(Deserialize)]
struct Stored {
    verdict: Option<Outcome>,
    #[serde(default)]
    score: u32,
    #[serde(default)]
    note: String,
}

impl From<Stored> for Review {
    fn from(stored: Stored) -> Self {
        let verdict = stored.verdict.unwrap_or(match stored.score {
            70.. => Outcome::Great,
            30.. => Outcome::Problems,
            _ => Outcome::Broken,
        });
        Self {
            verdict,
            note: stored.note,
        }
    }
}

/// Kept as one JSON object, by the name of the repository. Its number is not
/// known for a project that only a guide speaks of.
pub struct Kept<T> {
    path: PathBuf,
    pub all: HashMap<String, T>,
}

impl<T: Serialize + for<'a> Deserialize<'a>> Kept<T> {
    pub fn open(path: PathBuf) -> Self {
        let saved = state_file::read(&path)
            .inspect_err(|e| log::warn!("{}: {e}", path.display()))
            .unwrap_or_default();
        let all = saved.into_iter();
        let all = all.filter_map(|(id, v)| Some((id, serde_json::from_value(v).ok()?)));
        Self {
            all: all.collect(),
            path,
        }
    }

    pub fn of(&self, project: &Project) -> Option<&T> {
        self.all.get(&key(&project.repository.name))
    }

    /// `None` forgets it.
    pub fn set(&mut self, changes: Vec<(String, Option<T>)>) -> Result<(), String> {
        let saved = state_file::update(&self.path, |values| {
            for (id, value) in &changes {
                match value.as_ref().and_then(|v| serde_json::to_value(v).ok()) {
                    Some(value) => values.insert(id.clone(), value),
                    None => values.remove(id),
                };
            }
        });
        saved.map_err(|e| format!("Could not save {}: {e}", self.path.display()))?;
        for (id, value) in changes {
            match value {
                Some(value) => self.all.insert(id, value),
                None => self.all.remove(&id),
            };
        }
        Ok(())
    }
}

pub fn key(name: &str) -> String {
    name.to_lowercase()
}

const NATIVE: System = if cfg!(windows) {
    System::Windows
} else {
    System::Linux
};

/// How well a project suits a game, only to compare it with the others.
pub fn suits(project: &Project, evidence: Evidence, review: Option<&Review>) -> i32 {
    let guide = !project.port.is_empty();
    // The stars of a guide's project may not be known, but it is no stranger.
    let stars = project.repository.stars.max(if guide { 1000 } else { 0 });
    let mut score = ((f64::from(stars) + 1.0).log10() * 20.0) as i32;
    score += match evidence {
        Evidence::Id => 15,
        Evidence::Title => 0,
        Evidence::OtherCopy => -60,
    };
    score += match project.maturity {
        Maturity::Released => 10,
        Maturity::Beta => 0,
        Maturity::Early => -15,
        Maturity::Archived => -30,
    };
    if project.on(NATIVE) {
        score += 15;
    }
    if guide || project.manifest.is_some() {
        score += 10;
    }
    if !project.installable() {
        score -= 60;
    }
    if let Some(m) = &project.manifest {
        score += 4 * i32::from(!m.saves.is_empty()) + 3 * i32::from(!m.settings.is_empty());
    }
    // Yours counts more than what anyone else thinks.
    score
        + review.map_or(0, |r| match r.verdict {
            Outcome::Great => 40,
            Outcome::Problems => -20,
            Outcome::Broken => -50,
        })
}

/// Hard requirements for a recommendation, independent of popularity.
pub(super) fn eligible(project: &Project, evidence: Evidence, review: Option<&Review>) -> bool {
    let guide = !project.port.is_empty();
    let liked = review.is_some_and(|r| r.verdict == Outcome::Great);
    let known = guide || evidence == Evidence::Id || project.repository.stars >= 20 || liked;
    !(evidence == Evidence::OtherCopy
        || matches!(project.maturity, Maturity::Archived | Maturity::Early)
        || project.test
        || (!guide && project.refusal(NATIVE).is_some())
        || !known
        || review.is_some_and(|r| r.verdict == Outcome::Broken))
}

/// Explain a recommendation without presenting project claims as play tests.
pub fn reason(project: &Project, evidence: Evidence, review: Option<&Review>) -> Option<String> {
    if !eligible(project, evidence, review) {
        return None;
    }
    let guide = !project.port.is_empty();
    let liked = review.is_some_and(|r| r.verdict == Outcome::Great);
    let reasons = [
        (liked, "you liked it"),
        (guide, "Rift has a guide for it"),
        (evidence == Evidence::Id, "its game ID matches"),
        (project.repository.stars >= 100, "many people follow it"),
        (
            project.on(NATIVE),
            if cfg!(windows) {
                "it offers a Windows build"
            } else {
                "it offers a Linux build"
            },
        ),
        (
            project.maturity == Maturity::Released,
            "it has a full release",
        ),
        (
            project
                .manifest
                .as_ref()
                .is_some_and(|m| !m.saves.is_empty()),
            "it lists save locations",
        ),
        (project.manifest.is_some(), "Rift can set it up"),
    ];
    let reasons = reasons
        .iter()
        .filter(|(true_, _)| *true_)
        .map(|(_, why)| *why);
    let text = reasons.take(4).collect::<Vec<_>>().join(", ");
    let mut letters = text.chars();
    let first = letters.next()?.to_uppercase();
    Some(first.chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::super::github::{File, Release, Repository};
    use super::*;

    fn project(stars: u32, tag: &str, sha: &str) -> Project {
        Project::new(Repository {
            name: "someone/star".into(),
            stars,
            releases: vec![Release {
                tag: tag.into(),
                files: vec![File {
                    name: if cfg!(windows) {
                        "star-windows-x64.zip"
                    } else {
                        "star-linux-x64.zip"
                    }
                    .into(),
                    size: 1,
                    sha256: sha.into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    #[test]
    fn suggests_what_suits_best() {
        let known = project(9000, "v0.6", "a");
        let small = project(20, "v1.0", "a");
        let title = Evidence::Title;
        assert!(suits(&known, title, None) > suits(&small, title, None));
        assert!(suits(&known, Evidence::OtherCopy, None) < suits(&small, title, None));
        let bad = Review {
            verdict: Outcome::Broken,
            note: String::new(),
        };
        assert!(suits(&known, title, Some(&bad)) < suits(&small, title, None) + 40);
        assert_eq!(reason(&known, title, Some(&bad)), None);
        assert!(
            reason(&known, title, None)
                .unwrap()
                .starts_with("Many people")
        );
        assert_eq!(reason(&project(3, "v1", "a"), title, None), None);
        assert_eq!(reason(&project(9000, "v1", ""), title, None), None);
    }

    #[test]
    fn recommends_only_builds_for_this_system() {
        let mut one = project(9000, "v1", "a");
        let build = if cfg!(windows) {
            "a Windows build"
        } else {
            "a Linux build"
        };
        let why = reason(&one, Evidence::Title, None).unwrap();
        assert!(why.contains(build), "{why}");
        std::mem::swap(&mut one.linux, &mut one.windows);
        assert_eq!(reason(&one, Evidence::Title, None), None);
    }

    #[test]
    fn keeps_and_forgets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reviews.json");
        let review = Review {
            verdict: Outcome::Great,
            note: "Fine".into(),
        };
        let mut kept = Kept::open(path.clone());
        kept.set(vec![
            (key("A/b"), Some(review.clone())),
            (key("c/d"), Some(review.clone())),
        ])
        .unwrap();
        kept.set(vec![(key("c/d"), None)]).unwrap();
        let again = Kept::<Review>::open(path);
        assert_eq!(again.all, HashMap::from([(key("a/b"), review)]));
    }

    #[test]
    fn an_earlier_score_becomes_a_verdict() {
        for (score, verdict) in [
            (100, Outcome::Great),
            (70, Outcome::Great),
            (60, Outcome::Problems),
            (10, Outcome::Broken),
        ] {
            let old = serde_json::json!({ "score": score, "note": "x" });
            let review: Review = serde_json::from_value(old).unwrap();
            assert_eq!((review.verdict, review.note.as_str()), (verdict, "x"));
        }
    }
}
