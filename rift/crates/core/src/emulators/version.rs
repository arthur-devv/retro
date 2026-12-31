//! Which of two versions is newer, whoever wrote them down.

use std::cmp::Ordering::{self, Equal, Greater, Less};

struct Parts<'a> {
    epoch: u64,
    version: &'a str,
    /// The "-1" that a package adds.
    release: &'a str,
}

/// What a tag says after its v: "v2.8.2" and "v.0.22.0" are both numbers.
pub fn without_prefix(text: &str) -> &str {
    let rest = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let rest = rest.strip_prefix('.').unwrap_or(rest);
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        rest
    } else {
        text
    }
}

fn split(text: &str) -> Parts<'_> {
    let text = text.trim();
    let (epoch, version) = match text.split_once(':') {
        Some((epoch, rest)) if epoch.parse::<u64>().is_ok() => (epoch.parse().unwrap(), rest),
        _ => (0, text),
    };
    let version = without_prefix(version);
    // Only at the end and only as a number.
    let (version, release) = match version.rsplit_once('-') {
        Some((v, r)) if !v.is_empty() && r.parse::<f64>().is_ok() => (v, r),
        _ => (version, ""),
    };
    Parts {
        epoch,
        version,
        release,
    }
}

/// Runs of digits and runs of letters; everything else separates.
fn tokens(text: &str) -> Vec<&str> {
    let digit = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    text.split(|c: char| !c.is_alphanumeric())
        .flat_map(|word| {
            let mut runs = Vec::new();
            let mut start = 0;
            for (at, _) in word.char_indices().skip(1) {
                if digit(&word[at..]) != digit(&word[start..]) {
                    runs.push(&word[start..at]);
                    start = at;
                }
            }
            runs.push(&word[start..]);
            runs
        })
        .filter(|t| !t.is_empty())
        .collect()
}

fn compare_tokens(a: &str, b: &str) -> Ordering {
    // A version that ends is older than one that goes on with a number, but
    // newer than one that goes on with letters: 1.0rc1, 1.0, 1.0.1.
    let (a, b) = (tokens(a), tokens(b));
    let number = |t: &str| t.starts_with(|c: char| c.is_ascii_digit());
    let digits = |t: &str| t.trim_start_matches('0').to_owned();
    for i in 0..a.len().max(b.len()) {
        let order = match (a.get(i), b.get(i)) {
            (None, Some(t)) if number(t) => 0.cmp(&digits(t).len()),
            (None, _) => Greater,
            (Some(t), None) if number(t) => digits(t).len().cmp(&0),
            (_, None) => Less,
            (Some(x), Some(y)) => match (number(x), number(y)) {
                (true, true) => {
                    let (x, y) = (digits(x), digits(y));
                    x.len().cmp(&y.len()).then(x.cmp(&y))
                }
                (false, false) => x.to_lowercase().cmp(&y.to_lowercase()),
                (x, y) => x.cmp(&y),
            },
        };
        if order != Equal {
            return order;
        }
    }
    Equal
}

pub fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (split(a), split(b));
    let order = a
        .epoch
        .cmp(&b.epoch)
        .then_with(|| compare_tokens(a.version, b.version));
    if order != Equal || a.release.is_empty() || b.release.is_empty() {
        return order;
    }
    compare_tokens(a.release, b.release)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        for (a, b, expected) in [
            ("1.2.3", "1.2.3", Equal),
            ("v2.8.2", "2.8.2", Equal),
            ("v.0.22.0", "0.21.9", Greater),
            ("1.9", "1.10", Less),
            ("1.2", "1.2.1", Less),
            ("1.0", "1.0.0", Equal),
            ("1.0rc1", "1.0", Less),
            ("1:1.0-1", "9.0-1", Greater),
            ("0.10.5-2", "0.10.5-3", Less),
            ("0.10.5-2", "0.10.5", Equal),
            ("0.0.44-20787", "0.0.44-20790", Less),
            ("2026-09-01", "2026-12-01", Less),
            ("", "", Equal),
        ] {
            assert_eq!(compare(a, b), expected, "{a} {b}");
            assert_eq!(compare(b, a), expected.reverse(), "{b} {a}");
        }
    }
}
