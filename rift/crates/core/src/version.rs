//! Which release this is, from the version of the workspace.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Everything before 1.0, and any version that says it is not final, such as
/// 1.2.0-beta.1.
pub fn is_beta(version: &str) -> bool {
    let version = version.split('+').next().unwrap_or_default();
    version.starts_with("0.") || version.contains('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_which_releases_are_a_beta() {
        for beta in ["0.1.1", "0.9.0+build", "1.0.0-beta.1", "2.0.0-rc.1"] {
            assert!(is_beta(beta), "{beta}");
        }
        for done in ["1.0.0", "1.0.0+linux-x86", "10.2.3"] {
            assert!(!is_beta(done), "{done}");
        }
    }
}
