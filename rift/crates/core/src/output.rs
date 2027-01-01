//! The end of what a game wrote, to explain why it failed.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::task::JoinHandle;

/// Some emulators write without end, and only the end explains a failure.
const KEPT: usize = 64 * 1024;

/// What it leaves running can keep its output open for good.
const PATIENCE: Duration = Duration::from_millis(500);

/// Reads the output of one program, which goes on to Rift's own.
pub(crate) struct Output {
    kept: Arc<Mutex<VecDeque<u8>>>,
    readers: Vec<JoinHandle<()>>,
}

impl Output {
    pub fn of(child: &mut tokio::process::Child) -> Self {
        let kept = Arc::default();
        let mut readers = Vec::new();
        if let Some(from) = child.stdout.take() {
            readers.push(read(from, tokio::io::stdout(), &kept));
        }
        if let Some(from) = child.stderr.take() {
            readers.push(read(from, tokio::io::stderr(), &kept));
        }
        Self { kept, readers }
    }

    /// Call it once the program has closed. What it left running can still
    /// write, and is still read, so it is never held up.
    pub async fn end(self) -> String {
        let all = async {
            for reader in self.readers {
                let _ = reader.await;
            }
        };
        let _ = tokio::time::timeout(PATIENCE, all).await;
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let cut = kept.len() == KEPT;
        plain(kept.make_contiguous(), cut)
    }
}

fn read(
    mut from: impl AsyncRead + Unpin + Send + 'static,
    mut to: impl AsyncWrite + Unpin + Send + 'static,
    kept: &Arc<Mutex<VecDeque<u8>>>,
) -> JoinHandle<()> {
    let kept = kept.clone();
    tokio::spawn(async move {
        let mut part = vec![0; 8192];
        while let Ok(size @ 1..) = from.read(&mut part).await {
            {
                let mut kept = kept.lock().unwrap_or_else(|e| e.into_inner());
                kept.extend(&part[..size]);
                let extra = kept.len().saturating_sub(KEPT);
                kept.drain(..extra);
            }
            // There may be no terminal to write to.
            let _ = to.write_all(&part[..size]).await;
            let _ = to.flush().await;
        }
    })
}

/// Readable text, without the codes that colour it in a terminal.
fn plain(bytes: &[u8], cut: bool) -> String {
    let text = String::from_utf8_lossy(bytes);
    // The first line is seldom whole when there was more.
    let text = match text.split_once('\n') {
        Some((_, rest)) if cut => rest,
        _ => &text,
    };
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                // Ends with a letter or one of a few signs.
                Some('[') => drop(chars.find(|c| ('@'..='~').contains(c))),
                // A title or link, until a bell or another escape.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next_if_eq(&'\\');
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' if chars.peek() != Some(&'\n') => out.push('\n'),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim_end().trim_start_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_plain_text() {
        let colours = b"\x1b[1;31mError:\x1b[0m no core\r\n\x1b]0;title\x07next\x00 \xff\n\n";
        assert_eq!(plain(colours, false), "Error: no core\nnext \u{fffd}");
        assert_eq!(plain(b"alf a line\nwhole\n", true), "whole");
        assert_eq!(plain(b"10%\r20%\r", false), "10%\n20%");
        assert_eq!(plain(b"\x1b[", false), "");
    }

    #[tokio::test]
    async fn only_the_end_is_kept() {
        let kept = Arc::default();
        let mut many = vec![b'x'; 3 * KEPT];
        many.extend(b"\nlast");
        let done = read(std::io::Cursor::new(many), tokio::io::sink(), &kept);
        done.await.unwrap();
        let output = Output {
            kept,
            readers: vec![],
        };
        assert_eq!(output.kept.lock().unwrap().len(), KEPT);
        assert_eq!(output.end().await, "last");
    }
}
