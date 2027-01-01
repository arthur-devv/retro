//! Your Rift account, if you want one. Nothing else in Rift asks for it, and
//! nothing of your library is ever sent.

mod callback;
mod keeper;
mod reviews;
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex as Turn, Notify};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use ts_rs::TS;

use crate::artwork::MAX_INPUT_BYTES;
use crate::covers::{self, Picture};
use crate::network::Network;
use crate::state_file::{read_limited, write_atomic};
use callback::Callback;
pub use keeper::{Keeping, Keyring, SystemKeyring};
pub use reviews::{
    CommunityRating, ProjectOpinion, PublishedReview, ReviewDraft, ReviewPage, ReviewsOf,
};
pub use server::{Profile, Project, Provider, SignInWays};
use server::{Server, Session, Trouble, User};

const SIDE: u32 = 512;
/// How long the browser may take.
const SIGN_IN: Duration = Duration::from_secs(10 * 60);
/// Long enough to type the password of a keyring.
const UNLOCK: Duration = Duration::from_secs(120);
const KEEP_PICTURES: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum AccountStage {
    /// This Rift does not know a server, so there are no accounts.
    Off,
    Out,
    /// For the browser.
    Waiting,
    /// Signed in, but your profile is not there yet.
    Loading,
    /// Signed in for the first time: you have no username yet.
    New,
    In,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RiftAccount {
    pub stage: AccountStage,
    /// The page the browser should show, while waiting for it.
    pub page: String,
    /// Only when the stage is `in`.
    pub profile: Option<Profile>,
    pub email: String,
    /// `google`, `github` or `email`.
    pub provider: String,
    pub keeping: Keeping,
    /// Why the latest state could not be loaded, or empty.
    pub problem: String,
}

/// What is remembered for the next start. Nothing in it is secret.
#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    /// The server it is an account of.
    server: String,
    user: User,
    profile: Option<Profile>,
    keeping: Keeping,
}

#[derive(Default)]
struct State {
    saved: Option<Saved>,
    /// The server said there is no profile.
    missing: bool,
    page: String,
    problem: String,
    /// Raised by signing in and out, so that an older answer changes nothing.
    turn: u32,
    cancel: Arc<Notify>,
}

pub struct Accounts {
    server: Option<Server>,
    keeper: Arc<keeper::Keeper>,
    file: PathBuf,
    pictures: PathBuf,
    changed: Box<dyn Fn(RiftAccount) + Send + Sync>,
    notice: Box<dyn Fn(String) + Send + Sync>,
    /// Held while it is refreshed: a refresh token is good for one use.
    session: Turn<Option<Session>>,
    state: Mutex<State>,
}

/// Where Rift keeps what it knows of your account.
pub struct Places {
    pub data: PathBuf,
    pub cache: PathBuf,
}

const OFF: &str = "This version of Rift has no accounts.";

impl Accounts {
    pub fn new(
        project: Option<Project>,
        network: Arc<dyn Network>,
        keyring: Box<dyn Keyring>,
        places: Places,
        changed: Box<dyn Fn(RiftAccount) + Send + Sync>,
        notice: Box<dyn Fn(String) + Send + Sync>,
    ) -> Arc<Self> {
        let file = places.data.join("account.json");
        let saved = project.as_ref().and_then(|project| {
            let saved: Saved = serde_json::from_slice(&read_limited(&file, 65_536).ok()?).ok()?;
            (saved.server == project.url).then_some(saved)
        });
        Arc::new(Self {
            server: project.map(|p| Server::new(p, network)),
            keeper: Arc::new(keeper::Keeper::new(keyring, places.data.join("session"))),
            file,
            pictures: places.cache.join("avatars"),
            changed,
            notice,
            session: Turn::default(),
            state: Mutex::new(State {
                saved,
                ..State::default()
            }),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn server(&self) -> Result<&Server, String> {
        self.server.as_ref().ok_or(OFF.into())
    }

    pub fn view(&self) -> RiftAccount {
        let state = self.state();
        let saved = state.saved.as_ref();
        let profile = saved.and_then(|s| s.profile.clone());
        let stage = match saved {
            _ if self.server.is_none() => AccountStage::Off,
            None if state.page.is_empty() => AccountStage::Out,
            None => AccountStage::Waiting,
            Some(_) if profile.is_some() => AccountStage::In,
            Some(_) if state.missing => AccountStage::New,
            Some(_) => AccountStage::Loading,
        };
        RiftAccount {
            stage,
            page: state.page.clone(),
            profile,
            email: saved.map(|s| s.user.email.clone()).unwrap_or_default(),
            provider: saved.map(|s| s.user.provider.clone()).unwrap_or_default(),
            keeping: saved.map(|s| s.keeping).unwrap_or_default(),
            problem: state.problem.clone(),
        }
    }

    fn tell(&self) {
        (self.changed)(self.view());
    }

    /// Must be called inside a Tokio runtime. It asks nobody anything unless
    /// you signed in before.
    pub fn begin(self: &Arc<Self>) {
        if self.server.is_none() {
            return;
        }
        let this = self.clone();
        tokio::spawn(async move {
            let pictures = this.pictures.clone();
            let _ = spawn_blocking(move || forget_old(&pictures)).await;
            if this.state().saved.is_some() {
                this.reload().await;
            }
        });
    }

    // ── signing in ───────────────────────────────────────────────────

    pub async fn ways(&self) -> Result<SignInWays, String> {
        self.server()?.ways().await.map_err(|e| e.text())
    }

    /// A turn of its own, which ends an earlier try.
    fn start(&self) -> Result<(u32, Arc<Notify>), String> {
        let mut state = self.state();
        if state.saved.is_some() {
            return Err("You are signed in already.".into());
        }
        state.cancel.notify_one();
        state.cancel = Arc::new(Notify::new());
        state.turn += 1;
        state.page.clear();
        state.problem.clear();
        Ok((state.turn, state.cancel.clone()))
    }

    /// Sign in with the browser. `open` shows it a page. False when you
    /// stopped before it was done.
    pub async fn sign_in(
        &self,
        provider: Provider,
        open: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<bool, String> {
        let server = self.server()?;
        let (turn, cancel) = self.start()?;
        let result = tokio::select! {
            result = timeout(SIGN_IN, self.with_browser(server, turn, provider, open)) => {
                result.unwrap_or(Err("The browser took too long. Try again.".into()))
            }
            () = cancel.notified() => Ok(false),
        };
        {
            let mut state = self.state();
            if state.turn == turn {
                state.page.clear();
            }
        }
        self.tell();
        result
    }

    async fn with_browser(
        &self,
        server: &Server,
        turn: u32,
        provider: Provider,
        open: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<bool, String> {
        let callback = Callback::listen().await.map_err(|e| {
            log::error!("waiting for the browser: {e}");
            "Rift could not wait for the browser. Sign in by email instead.".to_owned()
        })?;
        let pkce = server::Pkce::new();
        let page = server.page(provider, &callback.address(), &pkce);
        self.state().page.clone_from(&page);
        self.tell();
        open(&page)?;
        let visit = callback.visit().await.map_err(|e| e.to_string())?;
        let result = match &visit.code {
            Ok(code) => match server.exchange(code, &pkce).await {
                Ok(session) => self.adopt(turn, session).await,
                Err(e) => Err(e.text()),
            },
            Err(why) if why == "access_denied" => {
                Err("Signing in was cancelled in the browser.".into())
            }
            Err(why) => {
                log::error!("signing in with the browser: {why}");
                Err("Signing in did not work. Try again, or use another way.".into())
            }
        };
        visit.answer(result == Ok(true)).await;
        result
    }

    /// Stop waiting for the browser.
    pub fn cancel(&self) {
        let state = self.state();
        if !state.page.is_empty() {
            state.cancel.notify_one();
        }
    }

    pub async fn send_code(&self, email: &str) -> Result<(), String> {
        let email = email.trim();
        let valid = email.len() <= 254
            && !email.contains(char::is_whitespace)
            && email
                .split_once('@')
                .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
        if !valid {
            return Err("Enter a valid email address.".into());
        }
        self.server()?.send_code(email).await.map_err(|e| e.text())
    }

    pub async fn verify(&self, email: &str, code: &str) -> Result<bool, String> {
        let server = self.server()?;
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if !(6..=10).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err("The code has only digits. Copy all of them from the email.".into());
        }
        let (turn, _) = self.start()?;
        let session = server.verify(email.trim(), &code).await;
        self.adopt(turn, session.map_err(|e| e.text())?).await
    }

    /// From here on you are signed in, even if the profile does not load.
    async fn adopt(&self, turn: u32, session: Session) -> Result<bool, String> {
        let server = self.server()?.project.url.clone();
        {
            let mut held = self.session.lock().await;
            {
                let mut state = self.state();
                if state.turn != turn {
                    return Ok(false);
                }
                // Too late to cancel.
                state.page.clear();
            }
            let keeping = self.keep(&session.refresh).await;
            let mut state = self.state();
            state.saved = Some(Saved {
                server,
                user: session.user.clone(),
                profile: None,
                keeping,
            });
            state.missing = false;
            *held = Some(session);
        }
        self.save();
        self.tell();
        self.reload().await;
        Ok(true)
    }

    async fn keep(&self, refresh: &str) -> Keeping {
        let (keeper, secret) = (self.keeper.clone(), refresh.to_owned());
        let kept = timeout(UNLOCK, spawn_blocking(move || keeper.set(&secret))).await;
        kept.ok().and_then(Result::ok).unwrap_or_default()
    }

    async fn kept(&self, keeping: Keeping) -> Result<Option<String>, Trouble> {
        let keeper = self.keeper.clone();
        let read = timeout(UNLOCK, spawn_blocking(move || keeper.get(keeping))).await;
        let read = read.map_err(|_| Trouble::Keyring)?;
        read.unwrap_or_else(|e| Err(e.to_string())).map_err(|why| {
            log::warn!("reading the sign-in: {why}");
            Trouble::Keyring
        })
    }

    /// What is remembered, without the secret. An account that is kept nowhere
    /// is gone after a restart, so that is not remembered.
    fn save(&self) {
        let saved = self.state().saved.clone();
        let saved = saved.filter(|s| s.keeping != Keeping::Memory);
        let result = match saved {
            None => match fs::remove_file(&self.file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Some(saved) => serde_json::to_vec_pretty(&saved)
                .map_err(Into::into)
                .and_then(|bytes| {
                    fs::create_dir_all(self.file.parent().expect("inside Rift's folder"))?;
                    write_atomic(&self.file, &bytes, 0o600)
                }),
        };
        if let Err(e) = result {
            log::error!("{}: {e}", self.file.display());
        }
    }

    // ── staying signed in ────────────────────────────────────────────

    /// A token that is good for at least a minute, and whose it is.
    async fn token(&self) -> Result<(String, String), Trouble> {
        let Some(server) = &self.server else {
            return Err(Trouble::SignedOut);
        };
        let mut held = self.session.lock().await;
        let (keeping, turn) = {
            let state = self.state();
            let saved = state.saved.as_ref().ok_or(Trouble::SignedOut)?;
            (saved.keeping, state.turn)
        };
        if let Some(session) = held.as_ref().filter(|s| s.is_fresh()) {
            return Ok((session.access.clone(), session.user.id.clone()));
        }
        let mut refresh = match &*held {
            Some(session) => Some(session.refresh.clone()),
            None => self.kept(keeping).await?,
        };
        while let Some(secret) = refresh {
            match server.refresh(&secret).await {
                Ok(session) => {
                    // Signing out may have begun meanwhile. It waits for this
                    // turn, and then removes what is kept here.
                    let keeping = self.keep(&session.refresh).await;
                    let answer = (session.access.clone(), session.user.id.clone());
                    let mut state = self.state();
                    if state.turn == turn
                        && let Some(saved) = &mut state.saved
                    {
                        saved.user = session.user.clone();
                        saved.keeping = keeping;
                    }
                    drop(state);
                    *held = Some(session);
                    self.save();
                    return Ok(answer);
                }
                Err(e) if e.ends_session() => {
                    // Another Rift may have used it, and kept the next one.
                    let newer = self.kept(keeping).await?;
                    refresh = newer.filter(|n| *n != secret);
                }
                Err(e) => return Err(e),
            }
        }
        *held = None;
        drop(held);
        if self.forget(turn).await {
            (self.notice)("Your Rift account was signed out. Sign in again to use it.".into());
        }
        Err(Trouble::SignedOut)
    }

    /// Forget who is signed in on this computer.
    async fn forget(&self, turn: u32) -> bool {
        let kept = {
            let mut state = self.state();
            if state.turn != turn {
                return false;
            }
            let Some(saved) = state.saved.take() else {
                return false;
            };
            state.missing = false;
            state.problem.clear();
            state.turn += 1;
            saved.keeping
        };
        self.save();
        self.tell();
        let mut held = self.session.lock().await;
        // Someone else signed in while this waited.
        if self.state().saved.is_none() {
            *held = None;
            let keeper = self.keeper.clone();
            let cleared = spawn_blocking(move || keeper.clear(kept));
            let _ = timeout(UNLOCK, cleared).await;
        }
        true
    }

    /// Get your profile again. What was known stays while it cannot be.
    pub async fn reload(&self) {
        let Some(server) = &self.server else { return };
        let turn = self.state().turn;
        let found = async {
            let (token, id) = self.token().await?;
            server.own_profile(&token, &id).await
        };
        let found = found.await;
        {
            let mut state = self.state();
            if state.turn != turn || state.saved.is_none() {
                return;
            }
            match found {
                Ok(profile) => {
                    state.problem.clear();
                    state.missing = profile.is_none();
                    if let Some(saved) = &mut state.saved {
                        saved.profile = profile;
                    }
                }
                Err(e) => state.problem = e.text(),
            }
        }
        self.save();
        self.tell();
    }

    /// Also without a connection. Then only this computer forgets it.
    pub async fn sign_out(&self) {
        let Some(server) = &self.server else { return };
        let turn = self.state().turn;
        let token = match &*self.session.lock().await {
            Some(session) if session.is_fresh() => Some(session.access.clone()),
            _ => None,
        };
        let token = match token {
            Some(token) => Some(token),
            None => {
                let asked = timeout(Duration::from_secs(5), self.token()).await;
                asked.ok().and_then(Result::ok).map(|(token, _)| token)
            }
        };
        self.forget(turn).await;
        if let Some(token) = token
            && let Err(e) = server.sign_out(&token).await
        {
            log::warn!("the server was not told that you signed out: {e:?}");
        }
    }

    // ── your profile ─────────────────────────────────────────────────

    /// `free`, `taken`, `reserved` or `invalid`.
    pub async fn username_state(&self, name: &str) -> Result<String, String> {
        if !server::is_username(name) {
            return Ok("invalid".into());
        }
        let server = self.server()?;
        let (token, _) = self.token().await.map_err(|e| e.text())?;
        let state = server.username_state(&token, name).await;
        state.map_err(|e| e.text())
    }

    /// Show what the server answered.
    fn show(&self, turn: u32, profile: Profile) {
        {
            let mut state = self.state();
            if state.turn != turn {
                return;
            }
            state.missing = false;
            state.problem.clear();
            if let Some(saved) = &mut state.saved {
                saved.profile = Some(profile);
            }
        }
        self.save();
        self.tell();
    }

    /// Make your profile, or change it.
    pub async fn save_profile(
        &self,
        username: &str,
        display_name: &str,
        bio: &str,
    ) -> Result<(), String> {
        let server = self.server()?;
        let (turn, exists) = {
            let state = self.state();
            let saved = state.saved.as_ref();
            (state.turn, saved.is_some_and(|s| s.profile.is_some()))
        };
        let (token, id) = self.token().await.map_err(|e| e.text())?;
        let mut values = json!({
            "username": username.trim(),
            "display_name": display_name.trim(),
            "bio": bio.trim(),
        });
        let saved = if exists {
            server.change(&token, &id, values).await
        } else {
            values["id"] = Value::from(id);
            server.create(&token, values).await
        };
        self.show(turn, saved.map_err(|e| e.text())?);
        Ok(())
    }

    /// Give your profile the picture in this file.
    pub async fn set_picture(&self, file: PathBuf) -> Result<(), String> {
        let server = self.server()?;
        let turn = self.state().turn;
        let drawn = spawn_blocking(move || {
            let bytes = read_limited(&file, MAX_INPUT_BYTES).ok()?;
            covers::square(&bytes, SIDE)
        });
        let jpeg = drawn.await.ok().flatten().ok_or(
            "This is not a picture Rift can use. Choose a PNG, JPEG or WebP file up to 32 MB.",
        )?;
        let (token, id) = self.token().await.map_err(|e| e.text())?;
        let path = server::picture_path(&id);
        let old = self.picture_now();
        let set = async {
            // What an earlier try left behind would use up your place.
            server.tidy(&token, &id, &old).await?;
            server.upload(&token, &path, jpeg.clone()).await?;
            let values = json!({ "avatar_path": path });
            server.change(&token, &id, values).await
        };
        let profile = match set.await {
            Ok(profile) => profile,
            Err(e) => {
                // The profile has the old one still, unless only the answer
                // got lost.
                self.reload().await;
                if self.state().problem.is_empty() {
                    let _ = server.tidy(&token, &id, &self.picture_now()).await;
                }
                return Err(e.text());
            }
        };
        self.cache(&path, &jpeg);
        self.show(turn, profile);
        if let Err(e) = server.tidy(&token, &id, &path).await {
            log::warn!("your old picture is still there: {e:?}");
        }
        Ok(())
    }

    fn picture_now(&self) -> String {
        let state = self.state();
        let profile = state.saved.as_ref().and_then(|s| s.profile.as_ref());
        profile.map(|p| p.picture.clone()).unwrap_or_default()
    }

    pub async fn remove_picture(&self) -> Result<(), String> {
        let server = self.server()?;
        let turn = self.state().turn;
        let (token, id) = self.token().await.map_err(|e| e.text())?;
        let values = json!({ "avatar_path": null });
        let changed = server.change(&token, &id, values).await;
        self.show(turn, changed.map_err(|e| e.text())?);
        let tidied = server.tidy(&token, &id, "").await;
        tidied.map_err(|e| format!("It is off your profile, but still stored. {}", e.text()))
    }

    /// Delete the account for good. `username` is typed to be sure, and empty
    /// when there is none yet. Your library and progress stay.
    pub async fn delete(&self, username: &str) -> Result<(), String> {
        let server = self.server()?;
        let (turn, name) = {
            let state = self.state();
            let profile = state.saved.as_ref().and_then(|s| s.profile.as_ref());
            (state.turn, profile.map(|p| p.username.clone()))
        };
        if username.trim() != name.unwrap_or_default() {
            return Err("Type your username to delete the account.".into());
        }
        let deleted = async {
            let (token, id) = self.token().await?;
            server.tidy(&token, &id, "").await?;
            server.delete_account(&token).await
        };
        if let Err(e) = deleted.await {
            self.reload().await;
            return Err(e.text());
        }
        self.forget(turn).await;
        let _ = fs::remove_dir_all(&self.pictures);
        Ok(())
    }

    // ── what everyone sees ───────────────────────────────────────────

    /// Nothing when nobody has this username.
    pub async fn profile(&self, username: &str) -> Result<Option<Profile>, String> {
        if !server::is_username(username) {
            return Ok(None);
        }
        let found = self.server()?.profile(username).await;
        found.map_err(|e| e.text())
    }

    fn cached(&self, path: &str) -> Option<PathBuf> {
        let (_, name) = path.split_once('/')?;
        server::is_picture(path).then(|| self.pictures.join(name))
    }

    fn cache(&self, path: &str, bytes: &[u8]) {
        let Some(file) = self.cached(path) else {
            return;
        };
        let saved =
            fs::create_dir_all(&self.pictures).and_then(|()| write_atomic(&file, bytes, 0o600));
        if let Err(e) = saved {
            log::warn!("{}: {e}", file.display());
        }
    }

    /// A profile picture, by its path on the server.
    pub async fn picture(&self, path: &str) -> Option<Picture> {
        let file = self.cached(path)?;
        let shown = |bytes| Picture {
            bytes,
            mime: "image/jpeg",
        };
        if let Ok(bytes) = read_limited(&file, MAX_INPUT_BYTES) {
            return Some(shown(bytes));
        }
        let bytes = self.server.as_ref()?.picture(path).await;
        let bytes = bytes.inspect_err(|e| log::warn!("{path}: {e:?}")).ok()?;
        // Whatever was sent, only a picture Rift drew is shown.
        let drawn = spawn_blocking(move || covers::square(&bytes, SIDE));
        let bytes = drawn.await.ok()??;
        self.cache(path, &bytes);
        Some(shown(bytes))
    }
}

/// Pictures of people you looked at long ago.
fn forget_old(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let time = entry.metadata().and_then(|m| m.modified()).ok();
        if time
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > KEEP_PICTURES)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests;
