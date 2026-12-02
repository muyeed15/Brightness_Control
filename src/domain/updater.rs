//! Application version and update status domain models.

use std::cmp::Ordering;
use std::fmt;

/// Semantic version with an optional pre-release tag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    /// Major version number.
    pub major: u16,
    /// Minor version number.
    pub minor: u16,
    /// Patch version number.
    pub patch: u16,
    /// Optional pre-release suffix (e.g., `"beta"`).
    pub pre: Option<String>,
}

impl Version {
    /// Creates a new `Version`.
    pub fn new(major: u16, minor: u16, patch: u16, pre: Option<&str>) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: pre.map(str::to_owned),
        }
    }

    /// Parses a semantic version string (`major.minor.patch` with optional `-pre`).
    ///
    /// Surrounding whitespace/newlines and an optional leading `v` are trimmed.
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        let trimmed = trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed);
        if trimmed.is_empty() {
            return Err("Empty version string".to_owned());
        }

        let without_build = match trimmed.split_once('+') {
            Some((ver_part, build_part)) => {
                if build_part.is_empty() {
                    return Err(format!("Empty build metadata in '{trimmed}'"));
                }
                ver_part
            }
            None => trimmed,
        };

        let (core, pre) = match without_build.split_once('-') {
            Some((core_part, pre_part)) => {
                if pre_part.is_empty() {
                    return Err(format!("Empty pre-release tag in '{trimmed}'"));
                }
                (core_part, Some(pre_part.to_owned()))
            }
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let major_str = parts
            .next()
            .ok_or_else(|| format!("Missing major version in '{trimmed}'"))?;
        let minor_str = parts
            .next()
            .ok_or_else(|| format!("Missing minor version in '{trimmed}'"))?;
        let patch_str = parts
            .next()
            .ok_or_else(|| format!("Missing patch version in '{trimmed}'"))?;
        if parts.next().is_some() {
            return Err(format!("Too many version components in '{trimmed}'"));
        }

        let major = major_str
            .parse::<u16>()
            .map_err(|_| format!("Invalid major version '{major_str}'"))?;
        let minor = minor_str
            .parse::<u16>()
            .map_err(|_| format!("Invalid minor version '{minor_str}'"))?;
        let patch = patch_str
            .parse::<u16>()
            .map_err(|_| format!("Invalid patch version '{patch_str}'"))?;

        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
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
    fn version_formats_with_and_without_prerelease() {
        let stable = Version::new(1, 5, 0, None);
        assert_eq!(stable.to_string(), "1.5.0");

        let prerelease = Version::new(2, 0, 0, Some("ui"));
        assert_eq!(prerelease.to_string(), "2.0.0-ui");
    }

    #[test]
    fn version_parse_handles_valid_and_whitespace_inputs() {
        assert_eq!(Version::parse("2.0.0"), Ok(Version::new(2, 0, 0, None)));
        assert_eq!(Version::parse("  1.5.0\n"), Ok(Version::new(1, 5, 0, None)));
        assert_eq!(
            Version::parse("v2.1.3-beta.1\r\n"),
            Ok(Version::new(2, 1, 3, Some("beta.1")))
        );
    }

    #[test]
    fn version_parse_rejects_invalid_inputs() {
        assert!(Version::parse("").is_err());
        assert!(Version::parse("1.5").is_err());
        assert!(Version::parse("1.2.3.4").is_err());
        assert!(Version::parse("1.2.x").is_err());
        assert!(Version::parse("1.2.3-").is_err());
    }

    #[test]
    fn version_ordering_respects_numeric_and_prerelease_precedence() {
        assert!(Version::new(2, 0, 0, None) > Version::new(1, 5, 0, None));
        assert!(Version::new(2, 1, 0, None) > Version::new(2, 0, 9, None));
        assert!(Version::new(2, 0, 0, None) > Version::new(2, 0, 0, Some("rc.1")));
        assert!(Version::new(2, 0, 0, Some("alpha")) < Version::new(2, 0, 0, None));
        assert!(Version::new(2, 0, 0, Some("beta")) > Version::new(2, 0, 0, Some("alpha")));
        assert_eq!(
            Version::parse("2.1.0-rc.1+build42"),
            Ok(Version::new(2, 1, 0, Some("rc.1")))
        );
        assert!(Version::parse("2.0.0+").is_err());
    }
}
