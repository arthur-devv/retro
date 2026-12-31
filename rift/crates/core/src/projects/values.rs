//! Changing single values in the settings file of a project. Everything else
//! in it, comments and order included, stays as it is.
//!
//! A key is written `Section/Key`, or alone when it is in no section.

use std::collections::BTreeMap;

use serde_json::Value;

/// What a line of a TOML or INI file is.
enum Line<'a> {
    Section(&'a str),
    /// The name, and where the value and what follows it begin.
    Entry(&'a str, usize, usize),
    Other,
}

fn read_line<'a>(line: &'a str, toml: bool) -> Line<'a> {
    let trimmed = line.trim();
    if trimmed.starts_with(['#', ';']) {
        return Line::Other;
    }
    if let Some(name) = trimmed.strip_prefix('[') {
        // "[[list]]" has no single value of any name.
        return Line::Section(name.split(']').next().unwrap_or_default().trim());
    }
    let Some(equals) = line.find('=') else {
        return Line::Other;
    };
    let rest = &line[equals + 1..];
    let begin = equals + 1 + (rest.len() - rest.trim_start().len());
    let mut end = line.trim_end().len().max(begin);
    // A comment may follow, but not inside quotes.
    let mut quote = None;
    for (i, c) in line[begin..end].char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if toml && matches!(c, '"' | '\'') => quote = Some(c),
            None if c == '#' && toml => {
                end = begin + line[begin..begin + i].trim_end().len();
                break;
            }
            None => {}
        }
    }
    Line::Entry(line[..equals].trim().trim_matches('"'), begin, end)
}

fn split(key: &str) -> (&str, &str) {
    key.rsplit_once('/').unwrap_or(("", key))
}

pub fn read(format: &str, text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if format == "json" {
        flatten(
            "",
            &serde_json::from_str(text).unwrap_or_default(),
            &mut out,
        );
        return out;
    }
    let mut section = "";
    for line in text.lines() {
        match read_line(line, format == "toml") {
            Line::Section(name) => section = name,
            Line::Entry(name, begin, end) => {
                let key = if section.is_empty() {
                    name.to_owned()
                } else {
                    format!("{section}/{name}")
                };
                out.entry(key)
                    .or_insert_with(|| line[begin..end].to_owned());
            }
            Line::Other => {}
        }
    }
    out
}

fn flatten(before: &str, value: &Value, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let key = if before.is_empty() {
                    key.clone()
                } else {
                    format!("{before}/{key}")
                };
                flatten(&key, value, out);
            }
        }
        Value::Null if before.is_empty() => {}
        value => {
            out.insert(before.into(), value.to_string());
        }
    }
}

/// Values mean the same whether or not a string has its quotes.
pub fn same(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.trim().trim_matches(['"', '\'']).to_owned();
    let (a, b) = (plain(a), plain(b));
    a == b
        || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if x == y)
        || (a.eq_ignore_ascii_case(&b) && matches!(&*b.to_lowercase(), "true" | "false"))
}

pub fn write(
    format: &str,
    text: &str,
    changes: &BTreeMap<String, String>,
) -> Result<String, String> {
    if changes.values().any(|v| v.contains(['\n', '\r', '\0'])) {
        return Err("A setting has a value that cannot be written.".into());
    }
    if format == "json" {
        return write_json(text, changes);
    }
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    let equals = match lines
        .iter()
        .find(|l| l.contains('=') && !l.trim_start().starts_with(['#', ';']))
    {
        Some(line) => {
            if line.contains(" = ") {
                " = "
            } else {
                "="
            }
        }
        None if format == "toml" => " = ",
        None => "=",
    };
    for (key, value) in changes {
        let (wanted, name) = split(key);
        let mut section = String::new();
        let mut last = wanted.is_empty().then_some(0);
        let mut found = None;
        for (i, line) in lines.iter().enumerate() {
            let here = |s: &str| s == wanted;
            match read_line(line, format == "toml") {
                Line::Section(next) => {
                    section = next.to_owned();
                    if here(&section) {
                        last = Some(i + 1);
                    }
                }
                Line::Entry(own, begin, stop) if here(&section) => {
                    if own == name {
                        found = Some((i, begin, stop));
                        break;
                    }
                    last = Some(i + 1);
                }
                _ => {}
            }
        }
        match (found, last) {
            (Some((i, begin, stop)), _) => lines[i].replace_range(begin..stop, value),
            (None, Some(place)) => lines.insert(place, format!("{name}{equals}{value}")),
            (None, None) => {
                if lines.last().is_some_and(|l| !l.is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{wanted}]"));
                lines.push(format!("{name}{equals}{value}"));
            }
        }
    }
    Ok(lines.join(end) + end)
}

fn write_json(text: &str, changes: &BTreeMap<String, String>) -> Result<String, String> {
    let mut root: Value = if text.trim().is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_str(text).map_err(|e| format!("Its settings file is damaged: {e}"))?
    };
    for (key, value) in changes {
        let mut place = &mut root;
        for part in key.split('/') {
            if !place.is_object() {
                *place = Value::Object(Default::default());
            }
            place = place
                .as_object_mut()
                .expect("made one")
                .entry(part)
                .or_insert(Value::Null);
        }
        *place = serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.clone()));
    }
    let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    Ok(text + "\n")
}

/// A number the way a slider wants it written: `%g`, `%d` or `%.2f`.
pub fn number(format: &str, value: f64) -> String {
    let format = if format.is_empty() { "%g" } else { format };
    let Some(start) = format.find('%') else {
        return value.to_string();
    };
    let rest = &format[start + 1..];
    let stop = rest
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let places = rest[..stop]
        .split('.')
        .nth(1)
        .and_then(|p| p.parse::<usize>().ok());
    let written = match rest[stop..].chars().next() {
        Some('d' | 'i' | 'u') => format!("{}", value.round() as i64),
        Some('f' | 'F') => format!("{value:.*}", places.unwrap_or(6).min(12)),
        // Without the noise of a binary fraction.
        _ => format!("{}", (value * 1e6).round() / 1e6),
    };
    let after = rest.get(stop + 1..).unwrap_or_default();
    format!("{}{written}{after}", &format[..start])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn changes_only_what_it_is_told() {
        let toml = "# mine\nscale = 1 # sharp\nname = \"a # b\"\n\n[Video]\nfull = false\n";
        let values = read("toml", toml);
        assert_eq!(values["scale"], "1");
        assert_eq!(values["name"], "\"a # b\"");
        assert_eq!(values["Video/full"], "false");
        let new = write(
            "toml",
            toml,
            &changes(&[
                ("scale", "2"),
                ("Video/full", "true"),
                ("Video/fps", "60"),
                ("Audio/on", "1"),
                ("top", "3"),
            ]),
        )
        .unwrap();
        assert_eq!(
            new,
            "# mine\nscale = 2 # sharp\nname = \"a # b\"\ntop = 3\n\n[Video]\nfull = true\nfps = 60\n\n[Audio]\non = 1\n"
        );

        let ini = "[A]\r\nx=1\r\n[B]\r\nx=2\r\n";
        let new = write("ini", ini, &changes(&[("B/x", "3"), ("A/y", "4")])).unwrap();
        assert_eq!(new, "[A]\r\nx=1\r\ny=4\r\n[B]\r\nx=3\r\n");
        assert_eq!(write("ini", "", &changes(&[("a", "b")])).unwrap(), "a=b\n");
        assert!(write("ini", "", &changes(&[("a", "b\nc=d")])).is_err());
    }

    #[test]
    fn changes_json() {
        let new = write(
            "json",
            r#"{"a":{"b":1},"c":"x"}"#,
            &changes(&[("a/b", "2"), ("a/d", "word")]),
        );
        let values = read("json", &new.unwrap());
        assert_eq!(
            (&*values["a/b"], &*values["a/d"], &*values["c"]),
            ("2", "\"word\"", "\"x\"")
        );
        assert!(write("json", "{", &changes(&[])).is_err());
    }

    #[test]
    fn compares_and_writes_values() {
        assert!(same("\"on\"", "on") && same("1.0", "1") && same("True", "true"));
        assert!(!same("On", "on") && !same("1", "2"));
        for (format, value, text) in [
            ("%.2f", 1.005, "1.00"),
            ("%d", 3.0, "3"),
            ("", 0.1 + 0.2, "0.3"),
            ("\"%g%\"", 5.0, "\"5%\""),
        ] {
            assert_eq!(number(format, value), text, "{format}");
        }
    }
}
