//! Which release this is, as the manifest of the workspace says.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MANIFEST: &str = include_str!("../../../Cargo.toml");

/// Whether this release is published as a beta.
pub fn is_beta() -> bool {
    channel(MANIFEST) == Some("beta")
}

/// The `channel` under `[workspace.metadata.release]`.
fn channel(manifest: &str) -> Option<&str> {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[workspace.metadata.release]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == "channel")
        .map(|(_, value)| value.trim().trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_release_says_what_it_is() {
        assert!(matches!(channel(MANIFEST), Some("beta" | "stable")));
    }

    #[test]
    fn only_the_release_channel_counts() {
        let manifest = |channel: &str| {
            format!(
                "[workspace.package]\nversion = \"0.2.0\"\n\n\
                 [workspace.metadata.release]\nchannel = \"{channel}\"\n\n[profile.release]\n"
            )
        };
        assert_eq!(channel(&manifest("beta")), Some("beta"));
        assert_eq!(channel(&manifest("stable")), Some("stable"));
        let elsewhere = "[workspace.metadata.release]\n[other]\nchannel = \"beta\"";
        assert_eq!(channel(elsewhere), None);
        assert_eq!(channel("version = \"0.1.0-beta.1\""), None);
    }
}
