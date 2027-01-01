//! What Rift asks of Supabase. The key is public and opens nothing by itself:
//! what someone may do is decided by `supabase/migrations`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use ts_rs::TS;
use url::Url;

use crate::network::{Failure, Network, Request, Sent};

const PATIENCE: Duration = Duration::from_secs(20);
const LIMIT: usize = 1024 * 1024;
pub(super) const COLUMNS: &str = "id,username,display_name,bio,avatar_path,is_official,created_at";

/// Which Supabase project, as in `project.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Project {
    pub url: String,
    /// The publishable one.
    pub key: String,
}

impl Project {
    /// The one Rift is built with, or the one a developer names.
    pub fn current() -> Option<Self> {
        let named = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let built: Self = serde_json::from_str(include_str!("project.json")).ok()?;
        let project = match (named("RIFT_SUPABASE_URL"), named("RIFT_SUPABASE_KEY")) {
            (Some(url), Some(key)) => Self { url, key },
            _ => built,
        };
        if project.url.is_empty() && project.key.is_empty() {
            return None;
        }
        project
            .checked()
            .inspect_err(|why| log::error!("accounts are off: {why}"))
            .ok()
    }

    /// Refuses a key that could do more than anyone may.
    pub fn checked(self) -> Result<Self, &'static str> {
        let url = Url::parse(&self.url).map_err(|_| "the project has no valid address")?;
        if url.scheme() != "https" || url.path() != "/" || url.query().is_some() {
            return Err("the address has to be like https://name.supabase.co");
        }
        // Older projects have a token, which says whose it is.
        let role = || {
            let part = self.key.split('.').nth(1)?;
            let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).ok()?).ok()?;
            Some(claims["role"] == "anon")
        };
        if !self.key.starts_with("sb_publishable_") && role() != Some(true) {
            return Err("this is not a publishable key");
        }
        Ok(Self {
            url: url.as_str().trim_end_matches('/').into(),
            key: self.key,
        })
    }
}

/// A way to sign in with the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Google,
    Github,
}

impl Provider {
    fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Github => "github",
        }
    }
}

/// The ways to sign in that are switched on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct SignInWays {
    pub google: bool,
    pub github: bool,
    pub email: bool,
}

/// What everyone may see of an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub bio: String,
    /// Changes with the picture; empty when there is none.
    pub picture: String,
    /// It belongs to the people who make Rift.
    pub official: bool,
    /// When the profile was made.
    pub created: String,
}

/// What only you see of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    /// `google`, `github` or `email`.
    pub provider: String,
}

pub struct Session {
    pub access: String,
    pub refresh: String,
    until: Instant,
    pub user: User,
}

impl Session {
    pub fn is_fresh(&self) -> bool {
        self.until > Instant::now() + Duration::from_secs(60)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    Network(Failure),
    /// The sign-in was ended, here or elsewhere.
    SignedOut,
    /// The keyring is locked, or does not answer.
    Keyring,
    /// The server's own name for it, as `otp_expired`, with what it said.
    Refused {
        status: u16,
        code: String,
        message: String,
    },
}

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Self {
        Self::Network(failure)
    }
}

impl Trouble {
    pub(super) fn strange() -> Self {
        Self::Refused {
            status: 200,
            code: String::new(),
            message: "an answer Rift does not understand".into(),
        }
    }

    fn says(&self, text: &str) -> bool {
        matches!(self, Self::Refused { code, message, .. } if code == text || message.contains(text))
    }

    /// Only these mean that signing in again is the one way on. Anything else
    /// may pass, and must not sign anyone out.
    pub fn ends_session(&self) -> bool {
        let over = [
            "refresh_token_not_found",
            "refresh_token_already_used",
            "session_not_found",
            "session_expired",
            "user_not_found",
            "user_banned",
            "invalid_grant",
            "Invalid Refresh Token",
        ];
        over.iter().any(|code| self.says(code))
    }

    pub fn text(&self) -> String {
        let known = [
            (
                "otp_expired",
                "This code is wrong, or too old. Check it, or ask for a new one.",
            ),
            (
                "over_email_send_rate_limit",
                "Too many codes were sent. Try again in a few minutes.",
            ),
            ("email_address_invalid", "Enter a valid email address."),
            (
                "email_address_not_authorized",
                "Rift cannot send a code to this address yet. Try another way to sign in.",
            ),
            (
                "email_provider_disabled",
                "Signing in by email is switched off for now.",
            ),
            (
                "provider_disabled",
                "This way to sign in is switched off for now.",
            ),
            ("signup_disabled", "New accounts cannot be made for now."),
            ("user_banned", "This account was blocked."),
            (
                "profiles_username_taken",
                "This username is taken, or looks like one that is.",
            ),
            ("username_reserved", "This username is reserved for Rift."),
            (
                "display_name_reserved",
                "This display name is reserved for Rift.",
            ),
            (
                "profiles_username_check",
                "A username has 3 to 20 letters a–z, digits and underscores.",
            ),
            (
                "profiles_display_name_check",
                "A display name has 1 to 40 characters.",
            ),
            (
                "profiles_bio_check",
                "The text about you can have 200 characters, on one line.",
            ),
            (
                "too_many_reviews",
                "You published a lot of reviews just now. Try again in an hour.",
            ),
            (
                "reviews_user_id_project_key",
                "This review cannot be changed. A moderator may have taken it down.",
            ),
            (
                "reviews_user_id_fkey",
                "Choose a username first. It is shown with your review.",
            ),
        ];
        match self {
            Self::Network(Failure::TimedOut) => {
                "Rift's account server takes too long to answer. Try again.".into()
            }
            Self::Network(Failure::Unreachable) => {
                "Could not reach Rift's account server. Check your connection.".into()
            }
            Self::Network(Failure::TooLarge) => {
                "Rift's account server sent more than Rift accepts.".into()
            }
            Self::SignedOut => "You are signed out. Sign in again.".into(),
            Self::Keyring => {
                "Rift could not read your sign-in. Unlock the keyring of your system and try again."
                    .into()
            }
            Self::Refused { status: 429, .. } if !self.says("over_email_send_rate_limit") => {
                "That was too often. Wait a minute and try again.".into()
            }
            Self::Refused {
                status,
                code,
                message,
            } => {
                if let Some((_, text)) = known.iter().find(|(code, _)| self.says(code)) {
                    return (*text).into();
                }
                // What it says is for developers.
                log::error!("the account server refused: {status} {code} {message}");
                format!("Rift's account server answered with an error ({status}). Try again later.")
            }
        }
    }
}

pub struct Pkce {
    verifier: String,
    challenge: String,
}

impl Pkce {
    pub fn new() -> Self {
        let verifier = URL_SAFE_NO_PAD.encode(random::<48>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        Self {
            verifier,
            challenge,
        }
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes
}

/// A new place for a picture, which nobody can guess before it is used.
pub fn picture_path(user: &str) -> String {
    let hex = crate::library::hex(&random::<16>());
    format!(
        "{user}/{}-{}-{}-{}-{}.jpg",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub fn is_picture(path: &str) -> bool {
    let id = |text: &str| {
        text.len() == 36
            && text
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
    };
    path.strip_suffix(".jpg")
        .and_then(|p| p.split_once('/'))
        .is_some_and(|(user, file)| id(user) && id(file))
}

/// The rule is the database's; this only saves a question.
pub fn is_username(name: &str) -> bool {
    let inner = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (3..=20).contains(&name.len())
        && name.bytes().all(|b| inner(b) || b == b'_')
        && !name.starts_with('_')
        && !name.ends_with('_')
}

pub struct Server {
    pub project: Project,
    network: Arc<dyn Network>,
}

pub(super) fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

fn session(value: &Value) -> Result<Session, Trouble> {
    let (access, refresh) = (text(&value["access_token"]), text(&value["refresh_token"]));
    let user = &value["user"];
    let user = User {
        id: text(&user["id"]),
        email: text(&user["email"]),
        provider: text(&user["app_metadata"]["provider"]),
    };
    let plain = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic());
    // The ID goes into addresses.
    let id = !user.id.is_empty() && user.id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    if !plain(&access) || !plain(&refresh) || !id {
        return Err(Trouble::strange());
    }
    let seconds = value["expires_in"].as_u64().unwrap_or(3600).min(86_400);
    Ok(Session {
        access,
        refresh,
        until: Instant::now() + Duration::from_secs(seconds),
        user,
    })
}

pub(super) fn profile(value: &Value) -> Option<Profile> {
    Some(Profile {
        id: value["id"].as_str()?.into(),
        username: value["username"].as_str()?.into(),
        display_name: value["display_name"].as_str()?.into(),
        bio: text(&value["bio"]),
        picture: text(&value["avatar_path"]),
        official: value["is_official"] == true,
        created: text(&value["created_at"]),
    })
}

fn first(value: &Value) -> Result<Option<Profile>, Trouble> {
    match value.as_array().ok_or_else(Trouble::strange)?.first() {
        Some(row) => profile(row).map(Some).ok_or_else(Trouble::strange),
        None => Ok(None),
    }
}

impl Server {
    pub fn new(project: Project, network: Arc<dyn Network>) -> Self {
        Self { project, network }
    }

    async fn bytes(
        &self,
        path: &str,
        token: Option<&str>,
        send: Option<Sent>,
    ) -> Result<Vec<u8>, Trouble> {
        let url = Url::parse(&format!("{}/{path}", self.project.url));
        let mut headers = vec![
            ("apikey", self.project.key.clone()),
            ("x-supabase-api-version", "2024-01-01".into()),
            // Give back what was written.
            ("prefer", "return=representation".into()),
        ];
        if let Some(token) = token {
            headers.push(("authorization", format!("Bearer {token}")));
        }
        let request = Request {
            url: url.map_err(|_| Trouble::strange())?,
            headers,
            redirects: false,
            send,
        };
        let whole = async {
            let mut reply = self.network.get(request).await?;
            let mut bytes = Vec::new();
            while let Some(piece) = reply.body.recv().await {
                bytes.extend(piece?);
                if bytes.len() > LIMIT {
                    return Err(Failure::TooLarge);
                }
            }
            Ok((reply.status, bytes))
        };
        let (status, bytes) = timeout(PATIENCE, whole)
            .await
            .unwrap_or(Err(Failure::TimedOut))?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        // Each part of Supabase has its own way to say what is wrong.
        let value: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let any = |names: &[&str]| {
            let mut found = names.iter().filter_map(|n| value[*n].as_str());
            found.next().unwrap_or_default().to_owned()
        };
        Err(Trouble::Refused {
            status,
            code: any(&["error_code", "code", "error"]),
            message: any(&["message", "msg", "error_description"]),
        })
    }

    pub async fn ask(
        &self,
        path: &str,
        token: Option<&str>,
        send: Option<(&'static str, Value)>,
    ) -> Result<Value, Trouble> {
        let send = send.map(|(method, value)| Sent::json(method, value.to_string()));
        let bytes = self.bytes(path, token, send).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|_| Trouble::strange())
    }

    // ── signing in ───────────────────────────────────────────────────

    pub async fn ways(&self) -> Result<SignInWays, Trouble> {
        let settings = self.ask("auth/v1/settings", None, None).await?;
        let on = |name: &str| settings["external"][name] == true;
        Ok(SignInWays {
            google: on("google"),
            github: on("github"),
            email: on("email"),
        })
    }

    /// The page to sign in on.
    pub fn page(&self, provider: Provider, back: &str, pkce: &Pkce) -> String {
        let mut url = Url::parse(&self.project.url).expect("checked before");
        url.set_path("/auth/v1/authorize");
        url.query_pairs_mut()
            .append_pair("provider", provider.id())
            .append_pair("redirect_to", back)
            .append_pair("code_challenge", &pkce.challenge)
            .append_pair("code_challenge_method", "s256")
            // Otherwise the browser takes the account it used last.
            .append_pair("prompt", "select_account");
        url.into()
    }

    pub async fn exchange(&self, code: &str, pkce: &Pkce) -> Result<Session, Trouble> {
        let sent = json!({ "auth_code": code, "code_verifier": pkce.verifier });
        let path = "auth/v1/token?grant_type=pkce";
        session(&self.ask(path, None, Some(("POST", sent))).await?)
    }

    pub async fn send_code(&self, email: &str) -> Result<(), Trouble> {
        let sent = json!({ "email": email, "create_user": true });
        let asked = self.ask("auth/v1/otp", None, Some(("POST", sent))).await;
        asked.map(drop)
    }

    pub async fn verify(&self, email: &str, code: &str) -> Result<Session, Trouble> {
        let sent = json!({ "type": "email", "email": email, "token": code });
        session(
            &self
                .ask("auth/v1/verify", None, Some(("POST", sent)))
                .await?,
        )
    }

    pub async fn refresh(&self, refresh: &str) -> Result<Session, Trouble> {
        let sent = json!({ "refresh_token": refresh });
        let path = "auth/v1/token?grant_type=refresh_token";
        session(&self.ask(path, None, Some(("POST", sent))).await?)
    }

    /// Only here. Other computers stay signed in.
    pub async fn sign_out(&self, token: &str) -> Result<(), Trouble> {
        let path = "auth/v1/logout?scope=local";
        let asked = self.ask(path, Some(token), Some(("POST", json!({})))).await;
        asked.map(drop)
    }

    // ── profiles ─────────────────────────────────────────────────────

    pub async fn own_profile(&self, token: &str, id: &str) -> Result<Option<Profile>, Trouble> {
        let path = format!("rest/v1/profiles?id=eq.{id}&select={COLUMNS}");
        first(&self.ask(&path, Some(token), None).await?)
    }

    /// `name` has to be a username. Nobody has to sign in for this.
    pub async fn profile(&self, name: &str) -> Result<Option<Profile>, Trouble> {
        let path = format!("rest/v1/profiles?username=eq.{name}&select={COLUMNS}");
        first(&self.ask(&path, None, None).await?)
    }

    pub async fn username_state(&self, token: &str, name: &str) -> Result<String, Trouble> {
        let sent = ("POST", json!({ "wanted": name }));
        let path = "rest/v1/rpc/username_state";
        let state = self.ask(path, Some(token), Some(sent)).await?;
        Ok(text(&state))
    }

    pub async fn create(&self, token: &str, values: Value) -> Result<Profile, Trouble> {
        let path = format!("rest/v1/profiles?select={COLUMNS}");
        let made = self.ask(&path, Some(token), Some(("POST", values))).await?;
        first(&made)?.ok_or_else(Trouble::strange)
    }

    pub async fn change(&self, token: &str, id: &str, values: Value) -> Result<Profile, Trouble> {
        let path = format!("rest/v1/profiles?id=eq.{id}&select={COLUMNS}");
        let sent = Some(("PATCH", values));
        let changed = self.ask(&path, Some(token), sent).await?;
        first(&changed)?.ok_or_else(Trouble::strange)
    }

    /// Everything of theirs but their pictures, which go first.
    pub async fn delete_account(&self, token: &str) -> Result<(), Trouble> {
        let path = "rest/v1/rpc/delete_account";
        let asked = self.ask(path, Some(token), Some(("POST", json!({})))).await;
        asked.map(drop)
    }

    // ── pictures ─────────────────────────────────────────────────────

    pub async fn upload(&self, token: &str, path: &str, jpeg: Vec<u8>) -> Result<(), Trouble> {
        let sent = Sent {
            method: "POST",
            kind: "image/jpeg",
            body: jpeg,
        };
        let path = format!("storage/v1/object/avatars/{path}");
        self.bytes(&path, Some(token), Some(sent)).await.map(drop)
    }

    /// Remove someone's pictures, all but one.
    pub async fn tidy(&self, token: &str, user: &str, keep: &str) -> Result<(), Trouble> {
        let sent = json!({ "prefix": user, "limit": 100, "offset": 0 });
        let path = "storage/v1/object/list/avatars";
        let list = self.ask(path, Some(token), Some(("POST", sent))).await?;
        let list = list.as_array().ok_or_else(Trouble::strange)?;
        let names = list.iter().filter_map(|f| f["name"].as_str());
        let old: Vec<_> = names
            .map(|name| format!("{user}/{name}"))
            .filter(|path| path != keep)
            .collect();
        if old.is_empty() {
            return Ok(());
        }
        let sent = Some(("DELETE", json!({ "prefixes": old })));
        let path = "storage/v1/object/avatars";
        self.ask(path, Some(token), sent).await.map(drop)
    }

    pub async fn picture(&self, path: &str) -> Result<Vec<u8>, Trouble> {
        let path = format!("storage/v1/object/public/avatars/{path}");
        self.bytes(&path, None, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(url: &str, key: &str) -> Result<Project, &'static str> {
        let (url, key) = (url.into(), key.into());
        Project { url, key }.checked()
    }
    fn legacy(role: &str) -> String {
        let claims = URL_SAFE_NO_PAD.encode(json!({ "role": role }).to_string());
        format!("head.{claims}.signature")
    }

    /// The file is public. A key that does more must never be in it.
    #[test]
    fn rift_is_built_without_a_secret() {
        let text = include_str!("project.json");
        let built: Project = serde_json::from_str(text).unwrap();
        if !built.url.is_empty() || !built.key.is_empty() {
            built.checked().unwrap();
        }
        assert!(!text.contains("secret"));
    }

    #[test]
    fn takes_only_a_publishable_key() {
        let url = "https://abc.supabase.co";
        assert_eq!(
            project("https://abc.supabase.co/", "sb_publishable_x")
                .unwrap()
                .url,
            url
        );
        assert!(project(url, &legacy("anon")).is_ok());
        for key in ["sb_secret_x", &legacy("service_role"), "x", ""] {
            assert!(project(url, key).is_err(), "{key}");
        }
        for url in ["http://abc.supabase.co", "https://abc.supabase.co/rest", ""] {
            assert!(project(url, "sb_publishable_x").is_err(), "{url}");
        }
    }

    #[test]
    fn a_passing_problem_does_not_sign_out() {
        let refused = |status, code: &str| Trouble::Refused {
            status,
            code: code.into(),
            message: String::new(),
        };
        assert!(refused(400, "refresh_token_not_found").ends_session());
        for passing in [
            refused(500, "unexpected_failure"),
            refused(429, "over_request_rate_limit"),
            refused(401, ""),
            Trouble::Network(Failure::Unreachable),
            Trouble::Keyring,
        ] {
            assert!(!passing.ends_session(), "{passing:?}");
        }
    }

    #[test]
    fn a_proof_is_what_the_server_expects() {
        let pkce = Pkce::new();
        // RFC 7636: 43 to 128 characters.
        assert_eq!((pkce.verifier.len(), pkce.challenge.len()), (64, 43));
        assert_ne!(pkce.verifier, Pkce::new().verifier);
    }

    #[test]
    fn names_of_pictures_lead_nowhere_else() {
        let user = "00000000-0000-4000-8000-00000000000a";
        assert!(is_picture(&picture_path(user)));
        for bad in [
            "",
            "a/b.jpg",
            "../../etc/passwd",
            &format!("{user}/../{user}.jpg"),
        ] {
            assert!(!is_picture(bad), "{bad}");
        }
        assert!(is_username("ann_1") && is_username("269"));
        for bad in ["an", "Ann", "_ann", "ann_", "a&b", "é12"] {
            assert!(!is_username(bad), "{bad}");
        }
    }
}
