//! Non-blocking HTTP update checker fetching the remote version file.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::domain::updater::{UpdateStatus, Version, parse_release_version};

/// Remote version manifest URL matching the original application.
pub const VERSION_URL: &str =
    "https://raw.githubusercontent.com/muyeed15/Brightness_Control/main/version.txt";

/// Project download page opened in the user's default browser.
pub const DOWNLOAD_URL: &str = "https://sourceforge.net/projects/brightness-control/";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const VERSION_BODY_LIMIT: u64 = 1024;

/// Background-threaded update checker using `ureq` and `std::sync::mpsc`.
#[derive(Default)]
pub struct UpdateChecker {
    receiver: Option<Receiver<UpdateStatus>>,
}

impl UpdateChecker {
    /// Creates a new idle `UpdateChecker`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an asynchronous update check on a background thread and immediately
    /// returns [`UpdateStatus::Checking`].
    pub fn start_check(&mut self, current: Version) -> UpdateStatus {
        if self.receiver.is_some() {
            return UpdateStatus::Checking;
        }

        let (tx, rx) = mpsc::channel();
        match thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                let status = fetch_update_status(&current);
                let _ = tx.send(status);
            }) {
            Ok(_) => {
                self.receiver = Some(rx);
                UpdateStatus::Checking
            }
            Err(error) => failed("Could not start the update check.", error),
        }
    }

    /// Polls for a completed background update check without blocking.
    pub fn try_recv(&mut self) -> Option<UpdateStatus> {
        let rx = self.receiver.as_ref()?;
        match rx.try_recv() {
            Ok(status) => {
                self.receiver = None;
                Some(status)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                Some(UpdateStatus::Failed(
                    "Update check worker terminated unexpectedly.".to_owned(),
                ))
            }
        }
    }
}

fn fetch_update_status(current: &Version) -> UpdateStatus {
    let config = ureq::Agent::config_builder().timeout_global(Some(REQUEST_TIMEOUT));
    #[cfg(windows)]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent = ureq::Agent::new_with_config(config.build());

    let mut response = match agent.get(VERSION_URL).call() {
        Ok(resp) => resp,
        Err(err) => {
            return failed("Could not reach the update service.", err);
        }
    };

    read_version_body(response.body_mut(), current)
}

fn read_version_body(body: &mut ureq::Body, current: &Version) -> UpdateStatus {
    match body
        .with_config()
        .limit(VERSION_BODY_LIMIT)
        .read_to_string()
    {
        Ok(body) => evaluate_remote_version(&body, current),
        Err(err) => failed("Could not read the update response.", err),
    }
}

fn failed(message: &str, error: impl std::fmt::Display) -> UpdateStatus {
    eprintln!("{message} {error}");
    UpdateStatus::Failed(message.to_owned())
}

/// Evaluates a raw remote version string against `current`.
fn evaluate_remote_version(raw: &str, current: &Version) -> UpdateStatus {
    match parse_release_version(raw) {
        Ok(remote) if remote.cmp_precedence(current).is_gt() => {
            UpdateStatus::Available { latest: remote }
        }
        Ok(_) => UpdateStatus::UpToDate,
        Err(err) => failed("The update service returned an invalid version.", err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_remote_version_detects_newer_version() {
        let current = Version::new(2, 0, 0);
        assert_eq!(
            evaluate_remote_version("2.1.0\n", &current),
            UpdateStatus::Available {
                latest: Version::new(2, 1, 0),
            }
        );
    }

    #[test]
    fn evaluate_remote_version_reports_up_to_date_when_equal_or_older() {
        let current = Version::new(2, 0, 0);
        assert_eq!(
            evaluate_remote_version("2.0.0\n", &current),
            UpdateStatus::UpToDate
        );
        assert_eq!(
            evaluate_remote_version("1.5.0\n", &current),
            UpdateStatus::UpToDate
        );
        assert_eq!(
            evaluate_remote_version("2.0.0-alpha\n", &current),
            UpdateStatus::UpToDate
        );
    }

    #[test]
    fn evaluate_remote_version_reports_failed_on_invalid_body() {
        let current = Version::new(2, 0, 0);
        assert!(matches!(
            evaluate_remote_version("not-a-version", &current),
            UpdateStatus::Failed(_)
        ));
    }

    #[test]
    fn updater_uses_prerelease_precedence_and_ignores_build_metadata() {
        let current = parse_release_version("2.0.0-rc.2+build.5").unwrap();
        let latest = parse_release_version("2.0.0-rc.10").unwrap();
        assert_eq!(
            evaluate_remote_version("2.0.0-rc.10", &current),
            UpdateStatus::Available { latest }
        );
        assert_eq!(
            evaluate_remote_version("2.0.0-rc.2+build.10", &current),
            UpdateStatus::UpToDate
        );
    }

    #[test]
    fn oversized_version_body_is_rejected_even_with_a_valid_prefix() {
        let contents = format!("9.0.0{}", " ".repeat(VERSION_BODY_LIMIT as usize));
        let mut body = ureq::Body::builder().data(contents);
        assert!(matches!(
            read_version_body(&mut body, &Version::new(2, 0, 0)),
            UpdateStatus::Failed(_)
        ));
    }
}
