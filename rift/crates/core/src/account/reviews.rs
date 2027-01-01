//! Reviews that people publish with their account. Your own verdict and note in
//! Discover stay on this computer: see `projects::opinion`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::Accounts;
use super::server::{COLUMNS, Profile, Server, Trouble, profile, text};
use crate::projects::opinion::Outcome;

const PAGE: usize = 10;
/// Counted in characters, as the database does.
const LONGEST: usize = 2000;

/// How many people say what of a project.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct CommunityRating {
    pub great: u32,
    pub problems: u32,
    pub broken: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PublishedReview {
    /// The repository on GitHub, in small letters.
    pub project: String,
    pub verdict: Outcome,
    /// What happened, or empty.
    pub text: String,
    /// The author's computer, as far as they want to say.
    pub specs: String,
    /// What it was played on, `linux` or `windows`, or empty.
    pub system: String,
    pub version: String,
    /// A moderator took it down. Only its author gets such a one.
    pub hidden: bool,
    pub created: String,
    pub author: Profile,
}

/// Newest first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ReviewPage {
    pub reviews: Vec<PublishedReview>,
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ProjectOpinion {
    pub rating: Option<CommunityRating>,
    /// The same for each system it was played on, `linux` and `windows`. A
    /// review can leave that out.
    pub systems: BTreeMap<String, CommunityRating>,
    /// What you published. Nothing when you are signed out.
    pub yours: Option<PublishedReview>,
}

/// What you want to publish.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReviewDraft {
    pub verdict: Outcome,
    pub text: String,
    pub specs: String,
    pub system: String,
    pub version: String,
}

/// Whose reviews.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "type", content = "id", rename_all = "camelCase")]
pub enum ReviewsOf {
    /// A repository.
    Project(String),
    /// The ID of a profile.
    Person(String),
}

/// These go into addresses. The database has the same rule.
fn is_project(name: &str) -> bool {
    let part = |text: &str, most: usize| {
        (1..=most).contains(&text.len())
            && text.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')
            })
    };
    name.split_once('/')
        .is_some_and(|(owner, name)| part(owner, 39) && part(name, 100))
}

fn is_id(text: &str) -> bool {
    text.len() == 36 && text.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Without what the database refuses: signs nobody sees, and more than one
/// empty line.
fn plain(text: &str, most: usize) -> String {
    let unseen = |c: char| {
        c != '\n' && c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}'
                | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{3164}' | '\u{feff}' | '\u{ffa0}')
    };
    let text = text.replace("\r\n", "\n").replace('\t', " ");
    let mut out = String::new();
    for line in text.trim().lines().map(str::trim) {
        let line: String = line.chars().filter(|c| !unseen(*c)).collect();
        let line = line.trim();
        if line.is_empty() && (out.is_empty() || out.ends_with("\n\n")) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    let cut: String = out.trim().chars().take(most).collect();
    cut.trim().into()
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

fn review(value: &Value) -> Option<PublishedReview> {
    Some(PublishedReview {
        project: value["project"].as_str()?.into(),
        verdict: serde_json::from_value(value["verdict"].clone()).ok()?,
        text: text(&value["body"]),
        specs: text(&value["specs"]),
        system: text(&value["system"]),
        version: text(&value["version"]),
        hidden: value["hidden"] == true,
        created: text(&value["created_at"]),
        author: profile(&value["profiles"])?,
    })
}

fn all<T>(answer: &Value, read: impl Fn(&Value) -> Option<T>) -> Result<Vec<T>, Trouble> {
    let rows = answer.as_array().ok_or_else(Trouble::strange)?;
    rows.iter()
        .map(read)
        .collect::<Option<_>>()
        .ok_or_else(Trouble::strange)
}

fn rating(value: &Value) -> Option<(String, CommunityRating)> {
    let rating = CommunityRating {
        great: number(&value["great"])?,
        problems: number(&value["problems"])?,
        broken: number(&value["broken"])?,
    };
    Some((value["project"].as_str()?.into(), rating))
}

/// Counted here, because the database only keeps the sum of all systems.
fn by_system(answer: &Value) -> BTreeMap<String, CommunityRating> {
    let mut systems = BTreeMap::new();
    for row in answer.as_array().into_iter().flatten() {
        let system = row["system"].as_str().unwrap_or_default();
        let verdict = serde_json::from_value(row["verdict"].clone());
        let (true, Ok(verdict)) = (matches!(system, "linux" | "windows"), verdict) else {
            continue;
        };
        let rating = systems.entry(system.to_owned()).or_insert(CommunityRating {
            great: 0,
            problems: 0,
            broken: 0,
        });
        match verdict {
            Outcome::Great => rating.great += 1,
            Outcome::Problems => rating.problems += 1,
            Outcome::Broken => rating.broken += 1,
        }
    }
    systems
}

fn columns() -> String {
    format!(
        "select=project,verdict,body,specs,system,version,hidden,created_at,profiles({COLUMNS})"
    )
}

impl Server {
    /// Of every project, so that the server does not learn which ones you
    /// look at. It answers with the most rated ones if there are very many.
    async fn ratings(&self) -> Result<BTreeMap<String, CommunityRating>, Trouble> {
        let path =
            "rest/v1/project_ratings?select=project,great,problems,broken&order=reviews.desc";
        let found = all(&self.ask(path, None, None).await?, rating)?;
        Ok(found.into_iter().collect())
    }

    async fn rating(&self, project: &str) -> Result<Option<CommunityRating>, Trouble> {
        let path = format!(
            "rest/v1/project_ratings?project=eq.{project}&select=project,great,problems,broken"
        );
        let found = all(&self.ask(&path, None, None).await?, rating)?;
        Ok(found.into_iter().next().map(|(_, rating)| rating))
    }

    /// Of the newest thousand, which is as much as the server gives at once.
    async fn systems(&self, project: &str) -> Result<BTreeMap<String, CommunityRating>, Trouble> {
        let path = format!(
            "rest/v1/reviews?project=eq.{project}&select=system,verdict&order=created_at.desc&limit=1000"
        );
        Ok(by_system(&self.ask(&path, None, None).await?))
    }

    async fn reviews(&self, of: &str, skip: u32) -> Result<ReviewPage, Trouble> {
        let path = format!(
            "rest/v1/reviews?{of}&{}&order=created_at.desc,id&limit={}&offset={skip}",
            columns(),
            PAGE + 1,
        );
        let mut reviews = all(&self.ask(&path, None, None).await?, review)?;
        let more = reviews.len() > PAGE;
        reviews.truncate(PAGE);
        Ok(ReviewPage { reviews, more })
    }

    fn own(user: &str, project: &str) -> String {
        let columns = columns();
        format!("rest/v1/reviews?user_id=eq.{user}&project=eq.{project}&{columns}")
    }

    async fn own_review(
        &self,
        token: &str,
        user: &str,
        project: &str,
    ) -> Result<Option<PublishedReview>, Trouble> {
        let path = Self::own(user, project);
        let found = all(&self.ask(&path, Some(token), None).await?, review)?;
        Ok(found.into_iter().next())
    }

    /// Change the one that is there, or write the first.
    async fn publish(
        &self,
        token: &str,
        user: &str,
        project: &str,
        mut values: Value,
    ) -> Result<PublishedReview, Trouble> {
        let path = Self::own(user, project);
        let sent = Some(("PATCH", values.clone()));
        let changed = all(&self.ask(&path, Some(token), sent).await?, review)?;
        if let Some(review) = changed.into_iter().next() {
            return Ok(review);
        }
        values["user_id"] = user.into();
        values["project"] = project.into();
        let path = format!("rest/v1/reviews?{}", columns());
        let made = self.ask(&path, Some(token), Some(("POST", values))).await?;
        let made = all(&made, review)?;
        made.into_iter().next().ok_or_else(Trouble::strange)
    }

    async fn unpublish(&self, token: &str, user: &str, project: &str) -> Result<(), Trouble> {
        let path = format!("rest/v1/reviews?user_id=eq.{user}&project=eq.{project}&select=id");
        let sent = Some(("DELETE", json!({})));
        self.ask(&path, Some(token), sent).await.map(drop)
    }
}

impl Accounts {
    /// What others think of every project someone rated, by its repository.
    pub async fn ratings(&self) -> Result<BTreeMap<String, CommunityRating>, String> {
        self.server()?.ratings().await.map_err(|e| e.text())
    }

    /// Published reviews, a few at a time. Nobody has to sign in for this.
    pub async fn reviews(&self, of: &ReviewsOf, skip: u32) -> Result<ReviewPage, String> {
        let server = self.server()?;
        let filter = match of {
            ReviewsOf::Project(name) if is_project(name) => format!("project=eq.{name}"),
            ReviewsOf::Person(id) if is_id(id) => format!("user_id=eq.{id}"),
            _ => {
                return Ok(ReviewPage {
                    reviews: vec![],
                    more: false,
                });
            }
        };
        server.reviews(&filter, skip).await.map_err(|e| e.text())
    }

    /// The rating of one project, and your own published review.
    pub async fn opinion(&self, project: &str) -> Result<ProjectOpinion, String> {
        let server = self.server()?;
        if !is_project(project) {
            return Ok(ProjectOpinion {
                rating: None,
                systems: BTreeMap::new(),
                yours: None,
            });
        }
        let yours = async {
            if self.state().saved.is_none() {
                return Ok(None);
            }
            let (token, id) = self.token().await?;
            server.own_review(&token, &id, project).await
        };
        let (rating, systems, yours) =
            tokio::join!(server.rating(project), server.systems(project), yours);
        Ok(ProjectOpinion {
            rating: rating.map_err(|e| e.text())?,
            systems: systems.map_err(|e| e.text())?,
            yours: yours.map_err(|e| e.text())?,
        })
    }

    /// Show everyone what you think of a project, in place of what you
    /// published about it before.
    pub async fn publish(
        &self,
        project: &str,
        draft: &ReviewDraft,
    ) -> Result<PublishedReview, String> {
        let server = self.server()?;
        if !is_project(project) {
            return Err("This project cannot be reviewed.".into());
        }
        let values = json!({
            "verdict": draft.verdict,
            "body": plain(&draft.text, LONGEST),
            "specs": plain(&draft.specs.replace('\n', " "), 200),
            "system": plain(&draft.system, 40),
            "version": plain(&draft.version, 40).replace('\n', " "),
        });
        let (token, id) = self.token().await.map_err(|e| e.text())?;
        let published = server.publish(&token, &id, project, values).await;
        published.map_err(|e| e.text())
    }

    /// Take your published review away. What you said on this computer stays.
    pub async fn unpublish(&self, project: &str) -> Result<(), String> {
        let server = self.server()?;
        if !is_project(project) {
            return Ok(());
        }
        let (token, id) = self.token().await.map_err(|e| e.text())?;
        let removed = server.unpublish(&token, &id, project).await;
        removed.map_err(|e| e.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_has_only_what_people_see() {
        let text = "  Runs well.\r\n\r\n\r\n \t\nEven \u{202e}online\u{200b}. 日本 é 🎮 \n";
        assert_eq!(plain(text, 2000), "Runs well.\n\nEven online. 日本 é 🎮");
        assert_eq!(plain("a\n \u{200b}\n\n\nb\nc", 2000), "a\n\nb\nc");
        assert_eq!(plain("ab cd", 3), "ab");
        assert_eq!(plain(" \n\u{feff}\n", 2000), "");
    }

    #[test]
    fn only_a_repository_goes_into_an_address() {
        assert!(is_project("zelda64recomp/zelda64recomp") && is_project("a/b_c.d-e"));
        for bad in ["", "a", "A/b", "a/b/c", "a/b&select=*", "a/", "/b", "a/é"] {
            assert!(!is_project(bad), "{bad}");
        }
        assert!(is_id("00000000-0000-4000-8000-00000000000a") && !is_id("x&y"));
    }
}
