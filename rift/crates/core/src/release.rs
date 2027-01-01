//! Release discovery and optional signed desktop updates.
mod update;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use ts_rs::TS;
use url::Url;

use crate::emulators::releases::json as ask;
use crate::emulators::version::compare;
use crate::network::Network;
use crate::state_file;
use crate::version::{VERSION, is_beta};

/// The Qt application has releases of its own here, so the latest one is
/// seldom Rift's.
const RELEASES: &str = "https://api.github.com/repos/arthur-devv/rift/releases?per_page=50";
const TAG: &str = "rift-v";

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct NewRelease {
    /// The newer version, or empty.
    pub newer: String,
    pub checking: bool,
    pub automatic: bool,
    pub supported: bool,
    pub downloading: bool,
    pub ready: bool,
    pub problem: String,
}

#[derive(Default)]
struct State {
    latest: String,
    checked: Option<DateTime<Utc>>,
    checking: bool,
    automatic: bool,
    downloading: bool,
    ready: bool,
    problem: String,
}

pub struct Releases {
    target: Option<update::Target>,
    network: Arc<dyn Network>,
    settings: PathBuf,
    changed: Box<dyn Fn(NewRelease) + Send + Sync>,
    notice: Box<dyn Fn(String) + Send + Sync>,
    state: Mutex<State>,
}

/// Betas are only for those who have one.
fn latest(list: &Value, betas: bool) -> Option<(String, bool)> {
    list.as_array()?
        .iter()
        .filter(|r| r["draft"] == false)
        .filter_map(|r| {
            let beta = r["prerelease"].as_bool()?;
            let version = r["tag_name"].as_str()?.strip_prefix(TAG)?;
            // Only canonical release numbers may become URL components.
            let valid = version.len() < 32
                && version.split('.').count() == 3
                && version
                    .split('.')
                    .all(|n| n.parse::<u32>().is_ok_and(|v| v.to_string() == n));
            (valid && (betas || !beta)).then_some((version, beta))
        })
        .max_by(|a, b| compare(a.0, b.0))
        .map(|(v, beta)| (v.to_owned(), beta))
}

impl Releases {
    /// `settings` are those of the emulators, which are checked as often.
    pub fn new(
        network: Arc<dyn Network>,
        settings: PathBuf,
        changed: Box<dyn Fn(NewRelease) + Send + Sync>,
        notice: Box<dyn Fn(String) + Send + Sync>,
    ) -> Arc<Self> {
        let saved = state_file::read(&settings).unwrap_or_default();
        let target = update::Target::current();
        let automatic = target.is_some()
            && saved
                .get("automaticRift")
                .or_else(|| saved.get("autoCheck"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
        let saved = saved.get("rift").cloned().unwrap_or_default();
        Arc::new(Self {
            target,
            network,
            settings,
            changed,
            notice,
            state: Mutex::new(State {
                latest: saved["latest"].as_str().unwrap_or_default().into(),
                checked: saved["checked"].as_str().and_then(|t| t.parse().ok()),
                automatic,
                ..State::default()
            }),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn view(&self) -> NewRelease {
        let state = self.state();
        let newer = compare(&state.latest, VERSION).is_gt();
        NewRelease {
            newer: if newer {
                state.latest.clone()
            } else {
                String::new()
            },
            checking: state.checking,
            automatic: state.automatic,
            supported: self.target.is_some(),
            downloading: state.downloading,
            ready: state.ready,
            problem: state.problem.clone(),
        }
    }

    /// Wait for a replacement already in progress. A pending download can
    /// finish, but must not begin a replacement once the window is closing.
    pub(crate) fn shut_down(&self) {
        self.state().automatic = false;
    }

    pub fn set_automatic(self: &Arc<Self>, on: bool) -> Result<(), String> {
        if self.target.is_none() {
            return Err("This build uses manual updates.".into());
        }
        {
            let mut state = self.state();
            state_file::update(&self.settings, |s| {
                drop(s.insert("automaticRift".into(), on.into()))
            })
            .map_err(|e| format!("Could not save update preferences: {e}"))?;
            state.automatic = on;
            state.problem.clear();
        }
        (self.changed)(self.view());
        if on {
            self.check();
        }
        Ok(())
    }

    /// Automatic installs check at launch and hourly. Notifications alone are daily.
    pub fn begin(self: &Arc<Self>) {
        if self.state().automatic {
            self.look(false);
            return;
        }
        let checked = self.state().checked;
        if checked.is_none_or(|t| (Utc::now() - t).num_hours() >= 24) {
            self.look(false);
        }
    }

    /// Must be called inside a Tokio runtime.
    pub fn check(self: &Arc<Self>) {
        self.look(true);
    }

    fn look(self: &Arc<Self>, asked: bool) {
        {
            let mut state = self.state();
            if state.ready || state.checking {
                return;
            }
            state.checking = true;
            state.problem.clear();
        }
        (self.changed)(self.view());
        let this = self.clone();
        tokio::spawn(async move {
            let url = Url::parse(RELEASES).expect("a fixed address");
            let found = ask(&*this.network, url).await.and_then(|list| {
                latest(&list, is_beta())
                    .ok_or_else(|| "The releases of Rift could not be read.".to_string())
            });
            let before = this.view().newer;
            if let Ok((version, beta)) = &found {
                let download = {
                    let mut state = this.state();
                    state.latest.clone_from(version);
                    state.checked = Some(Utc::now());
                    state.downloading = state.automatic && compare(version, VERSION).is_gt();
                    state.downloading
                };
                this.save(version);
                if let Some(target) = this.target.as_ref().filter(|_| download) {
                    (this.changed)(this.view());
                    let result = target.download(&*this.network, version, *beta).await;
                    let mut state = this.state();
                    if state.automatic {
                        match result.and_then(|file| target.install(file)) {
                            Ok(()) => state.ready = true,
                            Err(e) => state.problem = e,
                        }
                    }
                }
            }
            {
                let mut state = this.state();
                state.checking = false;
                state.downloading = false;
            }
            let now = this.view();
            (this.changed)(now.clone());
            match found {
                Ok((version, _)) => {
                    if now.ready {
                        (this.notice)(format!(
                            "Rift {version} is installed. Reopen Rift when you’re ready."
                        ));
                    } else if !now.problem.is_empty() && (asked || now.newer != before) {
                        (this.notice)(format!(
                            "Rift {version} needs a manual update. See Settings → Downloads."
                        ));
                    } else if !now.newer.is_empty() && now.newer != before {
                        (this.notice)(format!(
                            "Rift {version} is available. Get it under Settings, About Rift"
                        ));
                    }
                }
                Err(why) if asked => (this.notice)(why),
                Err(why) => log::warn!("looking for a newer Rift: {why}"),
            }
        });
    }

    fn save(&self, latest: &str) {
        let checked = self.state().checked.map(|t| t.to_rfc3339());
        let entry = json!({ "latest": latest, "checked": checked });
        let saved = state_file::update(&self.settings, |s| drop(s.insert("rift".into(), entry)));
        if let Err(e) = saved {
            log::warn!("{}: {e}", self.settings.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{Answer, Failure, Reply, Request};
    use std::time::Duration;

    fn release(tag: &str, draft: bool, beta: bool) -> Value {
        json!({ "tag_name": tag, "draft": draft, "prerelease": beta })
    }

    #[test]
    fn finds_the_newest_release_of_rift() {
        let list = json!([
            release("v9.0.0", false, false),
            release("rift-v0.9.0", true, true),
            release("rift-v0.10.0", false, true),
            release("rift-v0.9.1", false, true),
            release("rift-v0.8.0", false, false),
            release("rift-vnext", false, true),
            release("rift-v900.0.0/other", false, false),
            release("rift-v01.0.0", false, false),
        ]);
        assert_eq!(latest(&list, true), Some(("0.10.0".into(), true)));
        assert_eq!(latest(&list, false), Some(("0.8.0".into(), false)));
        assert_eq!(latest(&json!([]), true), None);
        assert_eq!(latest(&json!({ "message": "no" }), true), None);
    }

    struct Fake(Result<&'static str, Failure>);
    impl Network for Fake {
        fn get(&self, request: Request) -> Answer<'_> {
            assert_eq!(request.url.as_str(), RELEASES);
            Box::pin(async {
                let (sender, body) = tokio::sync::mpsc::channel(1);
                sender.try_send(Ok(self.0?.into())).unwrap();
                Ok(Reply {
                    status: 200,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    type Heard = tokio::sync::mpsc::UnboundedReceiver<String>;

    fn releases(
        answer: Result<&'static str, Failure>,
    ) -> (tempfile::TempDir, Arc<Releases>, Heard) {
        let dir = tempfile::tempdir().unwrap();
        let (told, heard) = tokio::sync::mpsc::unbounded_channel();
        let releases = Releases::new(
            Arc::new(Fake(answer)),
            dir.path().join("emulators.json"),
            Box::new(|_| ()),
            Box::new(move |text| told.send(text).unwrap()),
        );
        (dir, releases, heard)
    }

    #[tokio::test]
    async fn says_once_that_there_is_a_newer_one() {
        let list = r#"[{"tag_name": "rift-v999.0.0", "draft": false, "prerelease": false}]"#;
        let (dir, releases, mut heard) = releases(Ok(list));
        releases.begin();
        let text = tokio::time::timeout(Duration::from_secs(5), heard.recv()).await;
        assert!(text.unwrap().unwrap().contains("999.0.0"));
        assert_eq!(releases.view().newer, "999.0.0");
        releases.begin();
        assert!(!releases.view().checking, "once a day");

        // It is still known after a restart.
        let again = Releases::new(
            Arc::new(Fake(Err(Failure::Unreachable))),
            dir.path().join("emulators.json"),
            Box::new(|_| ()),
            Box::new(|text| panic!("{text}")),
        );
        assert_eq!(again.view().newer, "999.0.0");
        again.begin();
    }

    #[tokio::test]
    async fn explains_a_failure_only_when_you_asked() {
        let (_dir, releases, mut heard) = releases(Err(Failure::Unreachable));
        releases.check();
        let text = tokio::time::timeout(Duration::from_secs(5), heard.recv()).await;
        assert!(text.unwrap().unwrap().contains("Could not reach"));
        assert_eq!(releases.view(), NewRelease::default());
    }
}
