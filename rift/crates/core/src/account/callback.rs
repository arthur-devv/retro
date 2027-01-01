//! Where the browser comes back to after signing in: an address on this
//! computer only, that exists while you are signing in.

use std::io;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use url::Url;

const PATIENCE: Duration = Duration::from_secs(10);
const LIMIT: usize = 16 * 1024;

pub struct Callback {
    listener: TcpListener,
    port: u16,
}

/// The browser waits for an answer until it is told how it went.
pub struct Visit {
    /// The code to exchange, or the name of what went wrong.
    pub code: Result<String, String>,
    stream: TcpStream,
}

impl Callback {
    pub async fn listen() -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        Ok(Self { listener, port })
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port)
    }

    /// Browsers also open connections they never use, so each has its own turn.
    pub async fn visit(&self) -> io::Result<Visit> {
        let (found, mut visits) = mpsc::channel(1);
        loop {
            tokio::select! {
                Some(visit) = visits.recv() => return Ok(visit),
                connection = self.listener.accept() => {
                    let (stream, _) = connection?;
                    let found = found.clone();
                    tokio::spawn(async move {
                        if let Ok(Some(visit)) = timeout(PATIENCE, read(stream)).await {
                            let _ = found.send(visit).await;
                        }
                    });
                }
            }
        }
    }
}

async fn read(mut stream: TcpStream) -> Option<Visit> {
    let mut bytes = Vec::new();
    while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
        if bytes.len() > LIMIT || stream.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    match code(text.lines().next()?) {
        Some(code) => Some(Visit { code, stream }),
        None => {
            let nothing =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(nothing.as_bytes()).await;
            None
        }
    }
}

/// From the first line of a request, if it is the one that is waited for.
fn code(line: &str) -> Option<Result<String, String>> {
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    if !target.starts_with('/') {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let value = |wanted: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(name, value)| name == wanted && !value.is_empty())
            .map(|(_, value)| value.into_owned())
    };
    match (value("code"), value("error")) {
        (_, Some(error)) => Some(Err(error)),
        (Some(code), None) => Some(Ok(code)),
        (None, None) => None,
    }
}

impl Visit {
    pub async fn answer(mut self, worked: bool) {
        let (title, text) = if worked {
            (
                "You are signed in",
                "You can close this tab and go back to Rift.",
            )
        } else {
            (
                "You are not signed in",
                "Close this tab and try again in Rift.",
            )
        };
        let page = format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{title} · Rift</title>\
             <style>body{{margin:0;min-height:100vh;display:grid;place-content:center;text-align:center;\
             font:18px system-ui,sans-serif;background:#18212d;color:#aab6c6}}h1{{margin:0 0 .4em;\
             font-size:32px;background:linear-gradient(90deg,#83b5ff,#b48cf2);background-clip:text;\
             -webkit-background-clip:text;color:transparent}}p{{margin:0}}</style>\
             <h1>{title}</h1><p>{text}</p></html>"
        );
        let answer = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
             Referrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let sent = async {
            self.stream.write_all(answer.as_bytes()).await?;
            self.stream.shutdown().await
        };
        if let Ok(Err(e)) = timeout(PATIENCE, sent).await {
            log::warn!("could not answer the browser: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_answer_it_waits_for() {
        let ok = |text: &str| Some(Ok(text.to_owned()));
        assert_eq!(code("GET /callback?code=a%2Bb HTTP/1.1"), ok("a+b"));
        assert_eq!(
            code("GET /callback?error=access_denied&error_description=no HTTP/1.1"),
            Some(Err("access_denied".into()))
        );
        for other in [
            "GET /favicon.ico HTTP/1.1",
            "GET /callback HTTP/1.1",
            "GET /callback?code= HTTP/1.1",
            "GET http://example.com/callback?code=a HTTP/1.1",
            "POST /callback?code=a HTTP/1.1",
            "",
        ] {
            assert_eq!(code(other), None, "{other}");
        }
    }

    #[tokio::test]
    async fn waits_past_connections_that_say_nothing() {
        let callback = Callback::listen().await.unwrap();
        let address = callback.address();
        let host = address
            .trim_start_matches("http://")
            .trim_end_matches("/callback")
            .to_owned();
        let browser = tokio::spawn(async move {
            let _silent = TcpStream::connect(&host).await.unwrap();
            let ask = async |target: &str| {
                let mut stream = TcpStream::connect(&host).await.unwrap();
                let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");
                stream.write_all(request.as_bytes()).await.unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).await.unwrap();
                answer
            };
            assert!(ask("/favicon.ico").await.starts_with("HTTP/1.1 404"));
            ask("/callback?code=abc").await
        });
        let visit = callback.visit().await.unwrap();
        assert_eq!(visit.code.as_deref(), Ok("abc"));
        visit.answer(true).await;
        assert!(browser.await.unwrap().contains("You are signed in"));
    }
}
