//! Application version and update status domain models.

pub use semver::Version;

/// Parses the plain-text release manifest, including an optional leading v.
pub fn parse_release_version(input: &str) -> Result<Version, semver::Error> {
    let version = input.trim();
    Version::parse(version.strip_prefix(['v', 'V']).unwrap_or(version))
}

/// State machine representing the application update check lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    /// No update check has been performed in this session.
    #[default]
    Idle,
    /// An update check is currently in progress.
    Checking,
    /// The current version is up to date.
    UpToDate,
    /// A newer version is available.
    Available {
        /// Latest available version.
        latest: Version,
    },
    /// The update check failed with a human-readable reason.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_release_manifest_with_whitespace_and_a_tag_prefix() {
        assert_eq!(
            parse_release_version("  v2.1.3-beta.10+build42\r\n")
                .unwrap()
                .to_string(),
            "2.1.3-beta.10+build42"
        );
    }

    #[test]
    fn rejects_invalid_semantic_versions_and_multiple_versions() {
        for invalid in [
            "",
            "1.5",
            "01.2.3",
            "1.2.3-beta.01",
            "2.0.0+",
            "2.0.0\n2.1.0",
        ] {
            assert!(parse_release_version(invalid).is_err(), "{invalid}");
        }
    }
}
