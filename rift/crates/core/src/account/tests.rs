//! The whole of it against a pretend Supabase. What the database allows is
//! tested in `supabase/tests`.

use std::collections::BTreeMap;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

use super::*;
use crate::network::{Answer, Failure, Reply, Request};
use crate::projects::opinion::Outcome::{self, Broken, Great, Problems};

const ANN: &str = "00000000-0000-4000-8000-00000000000a";

#[derive(Default)]
struct Remote {
    /// The refresh token that is good now, and how many there were.
    refresh: String,
    count: u32,
    profile: Option<Value>,
    pictures: BTreeMap<String, Vec<u8>>,
    reviews: Vec<Value>,
    /// What the access token is good for, in seconds.
    lasts: u64,
    offline: bool,
    /// Answer this path with an error.
    broken: Option<(&'static str, u16, Value)>,
    deleted: bool,
    asked: Vec<String>,
}

#[derive(Clone, Default)]
struct Supabase(Arc<Mutex<Remote>>);

impl Supabase {
    fn lock(&self) -> MutexGuard<'_, Remote> {
        self.0.lock().unwrap()
    }
    fn answer(&self, request: &Request) -> (u16, Vec<u8>) {
        let mut remote = self.lock();
        let path = request.url.path().to_owned();
        let method = request.send.as_ref().map_or("GET", |s| s.method);
        remote.asked.push(format!("{method} {path}"));
        let header = |name: &str| {
            let mut all = request.headers.iter();
            all.find(|(n, _)| *n == name).map(|(_, v)| v.clone())
        };
        assert_eq!(header("apikey").as_deref(), Some("sb_publishable_test"));
        if let Some((broken, status, answer)) = &remote.broken
            && path.contains(broken)
        {
            return (*status, answer.to_string().into());
        }
        let body = request.send.as_ref().map(|s| s.body.clone());
        let body = body.unwrap_or_default();
        let sent: Value = serde_json::from_slice(&body).unwrap_or_default();
        let ok = |value: Value| (200, value.to_string().into_bytes());
        let refused = |code: &str| (400, json!({ "code": code }).to_string().into_bytes());
        let query: BTreeMap<_, _> = request.url.query_pairs().into_owned().collect();

        let needs_token = path.contains("rpc")
            || path.contains("logout")
            || (path.contains("storage") && !path.contains("public"))
            || ((path.contains("profiles") || path.contains("reviews")) && method != "GET");
        if needs_token {
            let now = format!("Bearer access-{}", remote.count);
            assert_eq!(header("authorization"), Some(now), "{path}");
        }
        let session = |remote: &mut Remote| {
            remote.count += 1;
            remote.refresh = format!("refresh-{}", remote.count);
            ok(json!({
                "access_token": format!("access-{}", remote.count),
                "refresh_token": remote.refresh,
                "expires_in": remote.lasts,
                "user": {
                    "id": ANN, "email": "ann@example.com",
                    "app_metadata": { "provider": "google" },
                },
            }))
        };
        match (method, path.as_str()) {
            ("GET", "/auth/v1/settings") => ok(json!({
                "external": { "google": true, "github": false, "email": true }
            })),
            ("POST", "/auth/v1/otp") => ok(json!({})),
            ("POST", "/auth/v1/verify") => match sent["token"] == "123456" {
                true => session(&mut remote),
                false => refused("otp_expired"),
            },
            ("POST", "/auth/v1/token") => {
                let good = match query["grant_type"].as_str() {
                    "pkce" => sent["auth_code"] == "good" && sent["code_verifier"].is_string(),
                    _ => sent["refresh_token"] == remote.refresh && !remote.deleted,
                };
                match good {
                    true => session(&mut remote),
                    false => refused("refresh_token_not_found"),
                }
            }
            ("POST", "/auth/v1/logout") => (204, vec![]),
            (_, "/rest/v1/profiles") => {
                let mut row = remote.profile.clone();
                if method == "GET" {
                    let name = query.get("username").map(|n| n.replace("eq.", ""));
                    row = row.filter(|r| name.is_none_or(|n| r["username"] == n));
                } else {
                    let mut new = row.unwrap_or(json!({
                        "avatar_path": null, "is_official": false,
                        "created_at": "2027-01-01T12:00:00+00:00",
                    }));
                    for (key, value) in sent.as_object().unwrap() {
                        new[key] = value.clone();
                    }
                    remote.profile = Some(new.clone());
                    row = Some(new);
                }
                ok(Value::from_iter(row))
            }
            ("GET", "/rest/v1/project_ratings") => ok(json!([
                { "project": "a/b", "great": 8, "problems": 3, "broken": 1 },
            ])),
            (_, "/rest/v1/reviews") => {
                let wanted = |row: &Value| {
                    ["user_id", "project"].iter().all(|column| {
                        let filter = query.get(*column).map(|v| v.trim_start_matches("eq."));
                        filter.is_none_or(|f| row[*column] == f)
                    })
                };
                let profile = remote.profile.clone();
                let mut found: Vec<Value> = match method {
                    "POST" => {
                        let mut row = sent.clone();
                        row["created_at"] = "2027-01-02T12:00:00+00:00".into();
                        row["hidden"] = false.into();
                        remote.reviews.push(row.clone());
                        vec![row]
                    }
                    "DELETE" => {
                        remote.reviews.retain(|row| !wanted(row));
                        vec![]
                    }
                    _ => {
                        let own =
                            query.contains_key("user_id") && header("authorization").is_some();
                        let rows = remote.reviews.iter_mut().filter(|r| wanted(r));
                        rows.filter(|r| own || r["hidden"] == false)
                            .map(|row| {
                                if method == "PATCH" {
                                    for (key, value) in sent.as_object().unwrap() {
                                        row[key] = value.clone();
                                    }
                                }
                                row.clone()
                            })
                            .collect()
                    }
                };
                for row in &mut found {
                    row["profiles"] = profile.clone().unwrap();
                }
                let skip = query.get("offset").map_or(0, |n| n.parse().unwrap());
                let most = query.get("limit").map_or(100, |n| n.parse().unwrap());
                ok(found.into_iter().skip(skip).take(most).collect())
            }
            ("POST", "/rest/v1/rpc/username_state") => ok(json!("free")),
            ("POST", "/rest/v1/rpc/delete_account") => {
                assert!(remote.pictures.is_empty(), "pictures go first");
                remote.deleted = true;
                remote.profile = None;
                (204, vec![])
            }
            ("POST", "/storage/v1/object/list/avatars") => {
                assert_eq!(sent["prefix"], ANN);
                let names = remote.pictures.keys();
                let names = names.map(|p| json!({ "name": p.split_once('/').unwrap().1 }));
                ok(names.collect())
            }
            ("DELETE", "/storage/v1/object/avatars") => {
                for name in sent["prefixes"].as_array().unwrap() {
                    remote.pictures.remove(name.as_str().unwrap()).unwrap();
                }
                ok(json!([]))
            }
            ("POST", path) if path.starts_with("/storage/v1/object/avatars/") => {
                let name = path.trim_start_matches("/storage/v1/object/avatars/");
                remote.pictures.insert(name.into(), body);
                ok(json!({}))
            }
            ("GET", path) if path.starts_with("/storage/v1/object/public/avatars/") => {
                let name = path.trim_start_matches("/storage/v1/object/public/avatars/");
                match remote.pictures.get(name) {
                    Some(bytes) => (200, bytes.clone()),
                    None => (404, vec![]),
                }
            }
            other => panic!("{other:?}"),
        }
    }
}

impl Network for Supabase {
    fn get(&self, request: Request) -> Answer<'_> {
        Box::pin(async move {
            assert!(!request.redirects);
            if self.lock().offline {
                return Err(Failure::Unreachable);
            }
            let (status, bytes) = self.answer(&request);
            let (sender, body) = tokio::sync::mpsc::channel(1);
            sender.try_send(Ok(bytes)).unwrap();
            let wait = None;
            Ok(Reply {
                status,
                wait,
                spent: false,
                body,
            })
        })
    }
}

/// The keyring of the computer.
#[derive(Clone, Default)]
struct Ring(Arc<Mutex<(Option<String>, bool)>>);

impl Ring {
    fn secret(&self) -> Option<String> {
        self.0.lock().unwrap().0.clone()
    }
    fn lock(&self, locked: bool) {
        self.0.lock().unwrap().1 = locked;
    }
}

impl Keyring for Ring {
    fn get(&self) -> Result<Option<String>, String> {
        let ring = self.0.lock().unwrap();
        (!ring.1).then(|| ring.0.clone()).ok_or("locked".into())
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        let mut ring = self.0.lock().unwrap();
        if ring.1 {
            return Err("locked".into());
        }
        ring.0 = Some(secret.into());
        Ok(())
    }
    fn clear(&self) -> Result<(), String> {
        self.0.lock().unwrap().0 = None;
        Ok(())
    }
}

struct Computer {
    dir: tempfile::TempDir,
    remote: Supabase,
    ring: Ring,
    notices: Arc<Mutex<Vec<String>>>,
}

impl Computer {
    fn new() -> Self {
        let remote = Supabase::default();
        remote.lock().lasts = 3600;
        Self {
            dir: tempfile::tempdir().unwrap(),
            remote,
            ring: Ring::default(),
            notices: Arc::default(),
        }
    }
    /// Start Rift.
    fn rift(&self) -> Arc<Accounts> {
        let notices = self.notices.clone();
        let project = Project {
            url: "https://test.supabase.co".into(),
            key: "sb_publishable_test".into(),
        };
        Accounts::new(
            Some(project.checked().unwrap()),
            Arc::new(self.remote.clone()),
            Box::new(self.ring.clone()),
            Places {
                data: self.dir.path().join("data"),
                cache: self.dir.path().join("cache"),
            },
            Box::new(|_| ()),
            Box::new(move |text| notices.lock().unwrap().push(text)),
        )
    }
    async fn joined(&self) -> Arc<Accounts> {
        let rift = self.rift();
        assert!(rift.verify("ann@example.com", "123 456").await.unwrap());
        rift.save_profile("ann", "Ann", "").await.unwrap();
        rift
    }
    fn files(&self) -> String {
        let read = |name| fs::read_to_string(self.dir.path().join("data").join(name));
        read("account.json").unwrap_or_default() + &read("session").unwrap_or_default()
    }
    fn picture(&self, size: u32) -> PathBuf {
        let file = self.dir.path().join("photo.png");
        image::RgbImage::from_pixel(size, size * 2, image::Rgb([200, 30, 30]))
            .save(&file)
            .unwrap();
        file
    }
}

fn stage(rift: &Accounts) -> AccountStage {
    rift.view().stage
}

/// What the browser does after the provider's page.
async fn come_back(page: &str, answer: &str) -> String {
    let page = Url::parse(page).unwrap();
    let query: BTreeMap<_, _> = page.query_pairs().into_owned().collect();
    assert_eq!(page.path(), "/auth/v1/authorize");
    assert_eq!(query["code_challenge_method"], "s256");
    let back = Url::parse(&query["redirect_to"]).unwrap();
    assert_eq!(
        (back.host_str(), back.path()),
        (Some("127.0.0.1"), "/callback")
    );
    let host = ("127.0.0.1", back.port().unwrap());
    let mut stream = tokio::net::TcpStream::connect(host).await.unwrap();
    let request = format!("GET /callback?{answer} HTTP/1.1\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    text
}

#[tokio::test]
async fn without_an_account_nobody_is_asked_anything() {
    let computer = Computer::new();
    let rift = computer.rift();
    rift.begin();
    tokio::time::sleep(Duration::from_millis(50)).await;
    rift.reload().await;
    assert_eq!(stage(&rift), AccountStage::Out);
    assert!(computer.remote.lock().asked.is_empty());
    assert!(!computer.dir.path().join("data").exists());
}

#[tokio::test]
async fn a_build_without_a_server_has_no_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let rift = Accounts::new(
        None,
        Arc::new(Supabase::default()),
        Box::new(Ring::default()),
        Places {
            data: dir.path().into(),
            cache: dir.path().into(),
        },
        Box::new(|_| ()),
        Box::new(|_| ()),
    );
    rift.begin();
    assert_eq!(stage(&rift), AccountStage::Off);
    assert!(rift.ways().await.is_err());
    assert!(rift.verify("a@b.c", "123456").await.is_err());
}

#[tokio::test]
async fn signs_in_with_the_browser_and_stays_signed_in() {
    let computer = Computer::new();
    let rift = computer.rift();
    let ways = rift.ways().await.unwrap();
    assert!(ways.google && ways.email && !ways.github);

    let (shown, page) = tokio::sync::oneshot::channel::<String>();
    let browser = tokio::spawn(async move { come_back(&page.await.unwrap(), "code=good").await });
    let open = |page: &str| shown.send(page.to_owned());
    assert_eq!(rift.sign_in(Provider::Google, open).await, Ok(true));
    assert!(browser.await.unwrap().contains("You are signed in"));
    assert_eq!(stage(&rift), AccountStage::New);
    rift.save_profile(" ann ", "Ann", "Hello").await.unwrap();
    assert_eq!(stage(&rift), AccountStage::In);

    // The secret is in the keyring and nowhere else.
    assert_eq!(computer.ring.secret().as_deref(), Some("refresh-1"));
    assert!(!computer.files().contains("refresh-1") && !computer.files().contains("access-1"));

    // After a restart, also without a connection.
    computer.remote.lock().offline = true;
    let rift = computer.rift();
    assert_eq!(rift.view().profile.unwrap().username, "ann");
    rift.reload().await;
    assert_eq!(stage(&rift), AccountStage::In);
    assert!(rift.view().problem.contains("connection"));
    computer.remote.lock().offline = false;
    rift.reload().await;
    assert_eq!(rift.view().problem, "");
    assert_eq!(computer.ring.secret().as_deref(), Some("refresh-2"));
    assert!(computer.notices.lock().unwrap().is_empty());
}

#[tokio::test]
async fn says_when_the_browser_did_not_sign_in() {
    let computer = Computer::new();
    let rift = computer.rift();
    for (answer, says) in [
        ("error=access_denied", "cancelled"),
        ("error=server_error", "did not work"),
        ("code=someone-elses", "error"),
    ] {
        let (shown, page) = tokio::sync::oneshot::channel::<String>();
        let browser = tokio::spawn(async move { come_back(&page.await.unwrap(), answer).await });
        let open = |page: &str| shown.send(page.to_owned());
        let why = rift.sign_in(Provider::Google, open).await.unwrap_err();
        assert!(why.contains(says) || why.contains("Sign in again"), "{why}");
        assert!(browser.await.unwrap().contains("You are not signed in"));
        assert_eq!(stage(&rift), AccountStage::Out);
    }
    let why = rift.sign_in(Provider::Google, |_| Err("no browser".into()));
    assert_eq!(why.await.unwrap_err(), "no browser");
}

#[tokio::test]
async fn stops_waiting_for_the_browser() {
    let computer = Computer::new();
    let rift = computer.rift();
    let waiting = {
        let rift = rift.clone();
        tokio::spawn(async move { rift.sign_in(Provider::Google, |_| Ok(())).await })
    };
    while stage(&rift) != AccountStage::Waiting {
        tokio::task::yield_now().await;
    }
    rift.cancel();
    assert_eq!(waiting.await.unwrap(), Ok(false));
    assert_eq!(stage(&rift), AccountStage::Out);

    // Signing in another way ends it as well.
    let waiting = {
        let rift = rift.clone();
        tokio::spawn(async move { rift.sign_in(Provider::Google, |_| Ok(())).await })
    };
    while stage(&rift) != AccountStage::Waiting {
        tokio::task::yield_now().await;
    }
    assert!(rift.verify("ann@example.com", "123456").await.unwrap());
    assert_eq!(waiting.await.unwrap(), Ok(false));
    assert_eq!(stage(&rift), AccountStage::New);
}

#[tokio::test]
async fn checks_an_email_address_and_a_code() {
    let computer = Computer::new();
    let rift = computer.rift();
    for bad in ["", "ann", "ann@", "@b.c", "a b@c.d"] {
        assert!(rift.send_code(bad).await.is_err(), "{bad}");
    }
    assert!(computer.remote.lock().asked.is_empty());
    rift.send_code(" ann@example.com ").await.unwrap();
    assert!(rift.verify("ann@example.com", "12345").await.is_err());
    let why = rift.verify("ann@example.com", "654321").await.unwrap_err();
    assert!(why.contains("wrong, or too old"), "{why}");
    assert_eq!(stage(&rift), AccountStage::Out);
}

#[tokio::test]
async fn refreshes_once_however_many_ask() {
    let computer = Computer::new();
    computer.remote.lock().lasts = 30;
    let rift = computer.joined().await;
    computer.remote.lock().lasts = 3600;
    let before = computer.remote.lock().count;
    let all = (0..8).map(|_| {
        let rift = rift.clone();
        tokio::spawn(async move { rift.username_state("bob").await.unwrap() })
    });
    for one in all.collect::<Vec<_>>() {
        assert_eq!(one.await.unwrap(), "free");
    }
    assert_eq!(computer.remote.lock().count, before + 1);
}

#[tokio::test]
async fn only_an_ended_session_signs_out() {
    let computer = Computer::new();
    computer.joined().await;
    let rift = computer.rift();
    let broken = json!({ "code": "unexpected_failure" });
    computer.remote.lock().broken = Some(("/token", 500, broken));
    rift.reload().await;
    assert_eq!(stage(&rift), AccountStage::In);
    computer.remote.lock().broken = None;
    computer.ring.lock(true);
    rift.reload().await;
    assert!(rift.view().problem.contains("Unlock"));
    computer.ring.lock(false);

    // Another Rift had its turn in between.
    let other = computer.rift();
    computer.remote.lock().lasts = 30;
    rift.reload().await;
    other.reload().await;
    rift.reload().await;
    assert_eq!(
        (stage(&rift), stage(&other)),
        (AccountStage::In, AccountStage::In)
    );

    // Signed out from elsewhere.
    computer.remote.lock().refresh = "gone".into();
    rift.reload().await;
    assert_eq!(stage(&rift), AccountStage::Out);
    assert_eq!(computer.notices.lock().unwrap().len(), 1);
    assert_eq!(
        (computer.ring.secret(), computer.files().as_str()),
        (None, "")
    );
}

#[tokio::test]
async fn without_a_keyring_a_private_file_keeps_it() {
    let computer = Computer::new();
    computer.ring.lock(true);
    let rift = computer.joined().await;
    assert_eq!(rift.view().keeping, Keeping::File);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["session", "account.json"] {
            let file = computer.dir.path().join("data").join(name);
            let mode = file.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
    }
    // It moves as soon as there is one.
    computer.ring.lock(false);
    let rift = computer.rift();
    rift.reload().await;
    assert_eq!(rift.view().keeping, Keeping::System);
    assert!(!computer.dir.path().join("data/session").exists());
}

#[tokio::test]
async fn signs_out_also_without_a_connection() {
    for offline in [false, true] {
        let computer = Computer::new();
        let rift = computer.joined().await;
        computer.remote.lock().offline = offline;
        rift.sign_out().await;
        assert_eq!(stage(&rift), AccountStage::Out);
        assert_eq!(
            (computer.ring.secret(), computer.files().as_str()),
            (None, "")
        );
        let asked = computer.remote.lock().asked.join(" ");
        assert_eq!(asked.contains("logout"), !offline);
        assert_eq!(stage(&computer.rift()), AccountStage::Out);
    }
}

#[tokio::test]
async fn a_late_answer_does_not_sign_in_again() {
    let computer = Computer::new();
    let rift = computer.joined().await;
    let turn = rift.state().turn;
    let profile = rift.view().profile.unwrap();
    rift.sign_out().await;
    rift.show(turn, profile);
    assert_eq!(stage(&rift), AccountStage::Out);
}

#[tokio::test]
async fn explains_a_name_that_cannot_be_had() {
    let computer = Computer::new();
    let rift = computer.joined().await;
    assert_eq!(rift.username_state("Ann B").await.unwrap(), "invalid");
    for (answer, says) in [
        (
            json!({ "code": "23505", "message": "duplicate key value violates unique constraint \"profiles_username_taken\"" }),
            "taken",
        ),
        (
            json!({ "code": "23514", "message": "username_reserved" }),
            "reserved for Rift",
        ),
    ] {
        computer.remote.lock().broken = Some(("/profiles", 409, answer));
        let why = rift.save_profile("bob", "Bob", "").await.unwrap_err();
        assert!(why.contains(says), "{why}");
        assert_eq!(
            rift.view().profile.unwrap().username,
            "ann",
            "nothing changed"
        );
    }
}

#[tokio::test]
async fn a_picture_is_drawn_again_and_replaces_the_old_one() {
    let computer = Computer::new();
    let rift = computer.joined().await;
    rift.set_picture(computer.picture(900)).await.unwrap();
    let first = rift.view().profile.unwrap().picture;
    rift.set_picture(computer.picture(40)).await.unwrap();
    let second = rift.view().profile.unwrap().picture;
    assert_ne!(first, second);
    let stored = computer.remote.lock().pictures.clone();
    assert_eq!(stored.keys().collect::<Vec<_>>(), [&second]);
    let art = image::load_from_memory(&stored[&second]).unwrap();
    assert_eq!((art.width(), art.height()), (SIDE, SIDE));

    // It is there without a connection, and fetched when it is not.
    assert_eq!(rift.picture(&second).await.unwrap().bytes, stored[&second]);
    fs::remove_dir_all(computer.dir.path().join("cache")).unwrap();
    assert!(rift.picture(&second).await.is_some());
    assert!(rift.picture("../../data/account.json").await.is_none());

    // One that cannot be stored leaves nothing behind.
    computer.remote.lock().broken = Some(("/profiles", 500, json!({})));
    assert!(rift.set_picture(computer.picture(50)).await.is_err());
    computer.remote.lock().broken = None;
    rift.remove_picture().await.unwrap();
    assert_eq!(rift.view().profile.unwrap().picture, "");
    assert!(computer.remote.lock().pictures.is_empty());

    let text = computer.dir.path().join("text.png");
    fs::write(&text, "<script>").unwrap();
    assert!(
        rift.set_picture(text)
            .await
            .unwrap_err()
            .contains("not a picture")
    );
}

#[tokio::test]
async fn deletes_the_account_only_when_you_are_sure() {
    let computer = Computer::new();
    let rift = computer.joined().await;
    rift.set_picture(computer.picture(60)).await.unwrap();
    assert!(rift.delete("anna").await.is_err());
    assert!(rift.delete("").await.is_err());
    computer.remote.lock().offline = true;
    assert!(rift.delete("ann").await.is_err());
    assert_eq!(stage(&rift), AccountStage::In, "nothing was deleted");
    computer.remote.lock().offline = false;
    rift.delete("ann").await.unwrap();
    assert!(computer.remote.lock().deleted);
    assert_eq!(stage(&rift), AccountStage::Out);
    assert_eq!(
        (computer.ring.secret(), computer.files().as_str()),
        (None, "")
    );
}

#[tokio::test]
async fn anyone_can_look_at_a_profile() {
    let computer = Computer::new();
    computer.joined().await.sign_out().await;
    let rift = computer.rift();
    let before = computer.remote.lock().asked.len();
    assert_eq!(
        rift.profile("ann").await.unwrap().unwrap().display_name,
        "Ann"
    );
    assert_eq!(rift.profile("bob").await.unwrap(), None);
    assert_eq!(rift.profile("../ann&select=*").await.unwrap(), None);
    let after = computer.remote.lock().asked.len();
    assert_eq!(after - before, 2, "a wrong name is not even asked for");
}

fn draft(verdict: Outcome, text: &str) -> ReviewDraft {
    ReviewDraft {
        verdict,
        text: text.into(),
        specs: "AMD Ryzen 7 · 32 GB".into(),
        system: "linux".into(),
        version: "v1.2".into(),
    }
}

#[tokio::test]
async fn publishes_changes_and_removes_a_review() {
    let computer = Computer::new();
    let rift = computer.joined().await;
    let first = rift.publish("a/b", &draft(Great, " Runs well.\r\n")).await;
    let first = first.unwrap();
    assert_eq!((first.verdict, first.text.as_str()), (Great, "Runs well."));
    assert_eq!(first.author.username, "ann");
    rift.publish("a/b", &draft(Problems, "Slower now"))
        .await
        .unwrap();
    let of = ReviewsOf::Project("a/b".into());
    let page = rift.reviews(&of, 0).await.unwrap();
    assert_eq!((page.reviews.len(), page.more), (1, false));
    assert_eq!(page.reviews[0].verdict, Problems);
    let opinion = rift.opinion("a/b").await.unwrap();
    assert_eq!(opinion.yours, Some(page.reviews[0].clone()));
    assert_eq!(opinion.rating.unwrap().great, 8);
    for (who, system) in [("bob", "windows"), ("eve", "")] {
        computer.remote.lock().reviews.push(json!({
            "user_id": who, "project": "a/b", "verdict": "great",
            "system": system, "hidden": false,
        }));
    }
    let systems = rift.opinion("a/b").await.unwrap().systems;
    assert_eq!(systems.keys().collect::<Vec<_>>(), ["linux", "windows"]);
    assert_eq!((systems["linux"].problems, systems["linux"].great), (1, 0));
    assert_eq!(systems["windows"].great, 1);
    computer.remote.lock().reviews.truncate(1);

    // Taken down: gone for others, and you see why.
    computer.remote.lock().reviews[0]["hidden"] = true.into();
    assert!(rift.reviews(&of, 0).await.unwrap().reviews.is_empty());
    assert!(rift.opinion("a/b").await.unwrap().yours.unwrap().hidden);

    rift.unpublish("a/b").await.unwrap();
    assert_eq!(rift.opinion("a/b").await.unwrap().yours, None);
    assert!(rift.publish("a/b&x=y", &draft(Problems, "")).await.is_err());
}

#[tokio::test]
async fn reads_reviews_without_an_account_but_writes_none() {
    let computer = Computer::new();
    let ann = computer.joined().await;
    for n in 0..11 {
        ann.publish(&format!("a/b{n}"), &draft(Great, "x"))
            .await
            .unwrap();
    }
    ann.sign_out().await;
    let rift = computer.rift();
    let before = computer.remote.lock().asked.len();
    assert!(rift.publish("a/b", &draft(Great, "")).await.is_err());
    assert!(rift.unpublish("a/b1").await.is_err());
    assert_eq!(
        computer.remote.lock().asked.len(),
        before,
        "nothing was sent"
    );
    assert_eq!(rift.ratings().await.unwrap()["a/b"].broken, 1);
    assert_eq!(rift.opinion("a/b1").await.unwrap().yours, None);
    let of = ReviewsOf::Person(ANN.into());
    let page = rift.reviews(&of, 0).await.unwrap();
    assert_eq!((page.reviews.len(), page.more), (10, true));
    let rest = rift.reviews(&of, 10).await.unwrap();
    assert_eq!((rest.reviews.len(), rest.more), (1, false));
    computer.remote.lock().offline = true;
    assert!(rift.ratings().await.unwrap_err().contains("connection"));
}

/// Is the project in `project.json` set up? It only reads what is public.
#[tokio::test]
#[ignore = "asks the real server"]
async fn the_real_server_is_ready() {
    let project = Project::current().expect("there is a project");
    let server = Server::new(project, Arc::new(crate::network::Https::default()));
    let ways = server.ways().await.unwrap();
    println!("{ways:?}");
    assert!(ways.google || ways.github || ways.email);
    assert_eq!(server.profile("nobody_has_this").await.unwrap(), None);
    // What is switched on leads to the provider and not to an error.
    for (on, provider, host) in [
        (ways.google, Provider::Google, "accounts.google.com"),
        (ways.github, Provider::Github, "github.com"),
    ] {
        if on {
            let page = server.page(
                provider,
                "http://127.0.0.1:9/callback",
                &server::Pkce::new(),
            );
            let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
            let answer = client.build().unwrap().get(page).send().await.unwrap();
            let to = answer.headers()["location"].to_str().unwrap();
            assert_eq!(Url::parse(to).unwrap().host_str(), Some(host));
        }
    }
    // Signed out, nobody may do more than look.
    assert!(server.create("", json!({ "username": "x" })).await.is_err());
    assert!(server.delete_account("").await.is_err());
}

/// Everything Rift does, as two people who are made for it and removed again.
/// `supabase/tests/live.sh` runs it.
#[tokio::test]
#[ignore = "writes to the real server"]
async fn the_real_server_keeps_its_rules() {
    let project = Project::current().expect("there is a project");
    let network = Arc::new(crate::network::Https::default());
    let code = std::env::var("RIFT_LIVE_CODE").expect("run supabase/tests/live.sh");
    let tag = std::env::var("RIFT_LIVE_TAG").unwrap();
    let computer = Computer::new();
    let rift = |folder: &str, ring: &Ring| {
        Accounts::new(
            Some(project.clone()),
            network.clone(),
            Box::new(ring.clone()),
            Places {
                data: computer.dir.path().join(folder),
                cache: computer.dir.path().join(folder),
            },
            Box::new(|_| ()),
            Box::new(|_| ()),
        )
    };
    let server = Server::new(project.clone(), network.clone());
    let email = |who: &str| format!("{who}-{tag}@example.com");
    let (ring, other_ring) = (Ring::default(), Ring::default());
    let (ann, bob) = (rift("ann", &ring), rift("bob", &other_ring));

    // Signing in, with a wrong code first.
    let why = ann.verify(&email("ann"), "00000000").await.unwrap_err();
    assert!(why.contains("wrong, or too old"), "{why}");
    assert!(ann.verify(&email("ann"), &code).await.unwrap());
    assert!(bob.verify(&email("bob"), &code).await.unwrap());
    assert_eq!(
        (stage(&ann), stage(&bob)),
        (AccountStage::New, AccountStage::New)
    );

    // Names.
    let name = format!("ann_{tag}");
    assert_eq!(ann.username_state("r1ft").await.unwrap(), "reserved");
    assert_eq!(ann.username_state(&name).await.unwrap(), "free");
    for (username, shown) in [("r1ft", "Ann"), (name.as_str(), "Rift Support")] {
        let why = ann.save_profile(username, shown, "").await.unwrap_err();
        assert!(why.contains("reserved for Rift"), "{why}");
    }
    ann.save_profile(&name, "Ann", "Hello").await.unwrap();
    ann.save_profile(&name, "Ann B", "Hello again")
        .await
        .unwrap();
    assert_eq!(bob.username_state(&name).await.unwrap(), "taken");
    let why = bob.save_profile(&name, "Bob", "").await.unwrap_err();
    assert!(why.contains("taken"), "{why}");
    bob.save_profile(&format!("bob_{tag}"), "Bob", "")
        .await
        .unwrap();

    // A picture, twice, seen by someone who is signed out.
    ann.set_picture(computer.picture(300)).await.unwrap();
    ann.set_picture(computer.picture(700)).await.unwrap();
    let guest = rift("guest", &Ring::default());
    let seen = guest.profile(&name).await.unwrap().unwrap();
    assert_eq!(
        (seen.display_name.as_str(), seen.official),
        ("Ann B", false)
    );
    assert!(guest.picture(&seen.picture).await.is_some());

    // What Bob may not do to Ann, or for himself.
    let (token, bobs) = bob.token().await.unwrap();
    let anns = seen.id.clone();
    assert!(
        server
            .change(&token, &anns, json!({ "bio": "x" }))
            .await
            .is_err()
    );
    for values in [
        json!({ "is_official": true }),
        json!({ "created_at": "2000-01-01" }),
    ] {
        assert!(server.change(&token, &bobs, values).await.is_err());
    }
    let jpeg = covers::square(&fs::read(computer.picture(20)).unwrap(), 8).unwrap();
    let path = server::picture_path(&anns);
    assert!(server.upload(&token, &path, jpeg.clone()).await.is_err());
    let path = server::picture_path(&bobs).replace(".jpg", ".html");
    assert!(server.upload(&token, &path, jpeg).await.is_err());
    let _ = server.tidy(&token, &anns, "").await;
    let sent = Some(("DELETE", json!({ "prefixes": [seen.picture] })));
    let _ = server
        .ask("storage/v1/object/avatars", Some(&token), sent)
        .await;
    fs::remove_dir_all(computer.dir.path().join("guest")).unwrap();
    assert!(guest.picture(&seen.picture).await.is_some(), "still there");
    assert_eq!(guest.profile(&name).await.unwrap().unwrap(), seen);

    // Reviews: two people, one average, and everyone keeps to their own.
    let repository = format!("rift-test/{tag}");
    let of = ReviewsOf::Project(repository.clone());
    let text = "Runs well.\n\nAlso online. 日本 é";
    ann.publish(&repository, &draft(Great, "First"))
        .await
        .unwrap();
    let published = ann
        .publish(&repository, &draft(Problems, text))
        .await
        .unwrap();
    assert_eq!(
        (published.verdict, published.text.as_str()),
        (Problems, text)
    );
    assert_eq!(published.author, seen);
    bob.publish(&repository, &draft(Broken, "")).await.unwrap();
    let opinion = guest.opinion(&repository).await.unwrap();
    let average = CommunityRating {
        great: 0,
        problems: 1,
        broken: 1,
    };
    assert_eq!((opinion.rating, opinion.yours), (Some(average), None));
    assert_eq!(guest.ratings().await.unwrap()[&repository], average);
    let page = guest.reviews(&of, 0).await.unwrap();
    assert_eq!(page.reviews.len(), 2);
    assert!(page.reviews.contains(&published));
    assert_eq!(published.specs, "AMD Ryzen 7 · 32 GB");
    let person = ReviewsOf::Person(anns.clone());
    let hers = guest.reviews(&person, 0).await.unwrap();
    assert_eq!(hers.reviews, [published.clone()]);
    let yours = ann.opinion(&repository).await.unwrap().yours;
    assert_eq!(yours, Some(published));

    let forged = json!({ "user_id": anns, "project": "rift-test/forged", "verdict": "great" });
    for who in [None, Some(token.as_str())] {
        let sent = Some(("POST", forged.clone()));
        assert!(server.ask("rest/v1/reviews", who, sent).await.is_err());
        assert!(server.ask("rest/v1/sync_records", who, None).await.is_err());
    }
    let hers = format!("rest/v1/reviews?user_id=eq.{anns}");
    for (method, values) in [
        ("PATCH", json!({ "verdict": "broken" })),
        ("DELETE", json!({})),
    ] {
        let answer = server.ask(&hers, Some(&token), Some((method, values)));
        assert_eq!(answer.await.unwrap(), json!([]));
    }
    let own = format!("rest/v1/reviews?user_id=eq.{bobs}");
    for values in [json!({ "hidden": false }), json!({ "user_id": anns })] {
        let sent = Some(("PATCH", values));
        assert!(server.ask(&own, Some(&token), sent).await.is_err());
    }
    bob.unpublish(&repository).await.unwrap();
    let left = guest.opinion(&repository).await.unwrap().rating.unwrap();
    assert_eq!((left.problems, left.broken), (1, 0));

    for path in ["profiles?select=*", "rpc/username_state"] {
        let sent = path
            .contains("rpc")
            .then(|| ("POST", json!({ "wanted": "x" })));
        assert!(
            server
                .ask(&format!("rest/v1/{path}"), None, sent)
                .await
                .is_err()
        );
    }

    // After a restart the sign-in is renewed, and the old one is replaced.
    let before = ring.secret().unwrap();
    let ann = rift("ann", &ring);
    ann.reload().await;
    assert_eq!(
        (stage(&ann), ann.view().problem),
        (AccountStage::In, String::new())
    );
    assert_ne!(ring.secret().unwrap(), before);

    // Signing out ends it on the server too.
    let last = other_ring.secret().unwrap();
    bob.sign_out().await;
    let ended = server.refresh(&last).await.err().expect("it has ended");
    assert!(ended.ends_session(), "{ended:?}");

    ann.delete(&name).await.unwrap();
    assert_eq!(stage(&ann), AccountStage::Out);
    assert_eq!(guest.profile(&name).await.unwrap(), None);
    assert!(guest.reviews(&of, 0).await.unwrap().reviews.is_empty());
    // Copies that Supabase spread over the world go a few seconds later.
    let gone = async {
        while server.picture(&seen.picture).await.is_ok() {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    };
    timeout(Duration::from_secs(90), gone).await.unwrap();
}
