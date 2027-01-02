//! The internet, behind a trait that tests replace.

use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Method;
use reqwest::redirect::Policy;
use tokio::sync::mpsc;
use tokio::time::timeout;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Failure {
    TimedOut,
    Unreachable,
    TooLarge,
}

pub struct Request {
    pub url: Url,
    pub headers: Vec<(&'static str, String)>,
    /// Follow redirects, but only to https.
    pub redirects: bool,
    /// What to send. Without it this only asks.
    pub send: Option<Sent>,
}

pub struct Sent {
    /// `POST`, `PATCH` or `DELETE`.
    pub method: &'static str,
    /// What the body is, as `application/json`.
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Sent {
    pub fn json(method: &'static str, text: String) -> Self {
        Self {
            method,
            kind: "application/json",
            body: text.into_bytes(),
        }
    }
}

impl From<Url> for Request {
    fn from(url: Url) -> Self {
        Self {
            url,
            headers: vec![],
            redirects: true,
            send: None,
        }
    }
}

/// The body arrives in pieces. Dropping it ends the transfer.
pub struct Reply {
    pub status: u16,
    /// Seconds the server wants to be left alone, if it says so.
    pub wait: Option<u64>,
    /// Only the allowance for this kind of request is used up. Others may go.
    pub spent: bool,
    pub body: mpsc::Receiver<Result<Vec<u8>, Failure>>,
}

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<Reply, Failure>> + Send + 'a>>;

pub trait Network: Send + Sync {
    fn get(&self, request: Request) -> Answer<'_>;
}

/// The real one. Set up when it is first used.
#[derive(Default)]
pub struct Https {
    following: OnceLock<Option<reqwest::Client>>,
    strict: OnceLock<Option<reqwest::Client>>,
}

fn client(redirects: Policy) -> Option<reqwest::Client> {
    let patience = Duration::from_secs(30);
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(redirects)
        // GitHub refuses a request without one.
        .user_agent("Mozilla/5.0")
        .connect_timeout(patience)
        .read_timeout(patience);
    client.build().inspect_err(|e| log::error!("{e}")).ok()
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::TimedOut
        } else {
            Self::Unreachable
        }
    }
}

/// Nothing is left of one allowance. When everything is to slow down, GitHub
/// says `retry-after` instead, or nothing.
fn spent(headers: &reqwest::header::HeaderMap) -> bool {
    !headers.contains_key("retry-after")
        && headers
            .get("x-ratelimit-remaining")
            .is_some_and(|n| n.as_bytes() == b"0")
}

/// GitHub's two ways to say it: a number of seconds, or when an empty
/// allowance is filled again.
fn wait(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.parse::<u64>().ok();
    number("retry-after").or_else(|| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        (number("x-ratelimit-remaining")? == 0)
            .then(|| Some(number("x-ratelimit-reset")?.saturating_sub(now.as_secs())))?
    })
}

impl Network for Https {
    fn get(&self, request: Request) -> Answer<'_> {
        Box::pin(async move {
            let client = if request.redirects {
                self.following.get_or_init(|| client(Policy::default()))
            } else {
                self.strict.get_or_init(|| client(Policy::none()))
            };
            let client = client.as_ref().ok_or(Failure::Unreachable)?;
            let mut builder = match request.send {
                None => client.get(request.url),
                Some(sent) => {
                    let method = Method::from_bytes(sent.method.as_bytes());
                    client
                        .request(method.map_err(|_| Failure::Unreachable)?, request.url)
                        .header("content-type", sent.kind)
                        .body(sent.body)
                }
            };
            for (name, value) in request.headers {
                builder = builder.header(name, value);
            }
            let mut response = builder.send().await?;
            let status = response.status().as_u16();
            let wait = wait(response.headers());
            let spent = spent(response.headers());
            let (sender, body) = mpsc::channel(8);
            tokio::spawn(async move {
                loop {
                    let piece = match response.chunk().await {
                        Ok(Some(bytes)) => Ok(bytes.to_vec()),
                        Ok(None) => return,
                        Err(e) => Err(e.into()),
                    };
                    let last = piece.is_err();
                    if sender.send(piece).await.is_err() || last {
                        return;
                    }
                }
            });
            Ok(Reply {
                status,
                wait,
                spent,
                body,
            })
        })
    }
}

/// Ask a service that is only trusted at one address: no redirects, no more
/// than `limit` bytes and no longer than `patience`. The body is empty unless
/// the status is 200.
pub async fn ask(
    network: &dyn Network,
    url: Url,
    headers: Vec<(&'static str, String)>,
    limit: usize,
    patience: Duration,
) -> Result<(u16, Vec<u8>), Failure> {
    let answer = ask_politely(network, url, headers, limit, patience).await;
    answer.map(|(status, _, body)| (status, body))
}

/// The same, with the seconds the service wants to be left alone.
pub async fn ask_politely(
    network: &dyn Network,
    url: Url,
    headers: Vec<(&'static str, String)>,
    limit: usize,
    patience: Duration,
) -> Result<(u16, Option<u64>, Vec<u8>), Failure> {
    let request = Request {
        url,
        headers,
        redirects: false,
        send: None,
    };
    let whole = async {
        let mut reply = network.get(request).await?;
        let mut bytes = Vec::new();
        if reply.status == 200 {
            while let Some(piece) = reply.body.recv().await {
                bytes.extend(piece?);
                if bytes.len() > limit {
                    return Err(Failure::TooLarge);
                }
            }
        }
        Ok((reply.status, reply.wait, bytes))
    };
    timeout(patience, whole)
        .await
        .unwrap_or(Err(Failure::TimedOut))
}
