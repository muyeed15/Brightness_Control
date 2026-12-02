//! Non-blocking HTTP update checker fetching the remote version file.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::domain::updater::{UpdateStatus, Version};

/// Remote version manifest URL matching the original application.
pub const VERSION_URL: &str =
    "https://raw.githubusercontent.com/muyeed15/Brightness_Control/main/version.txt";

/// Project download page opened in the user's default browser.
pub const DOWNLOAD_URL: &str = "https://sourceforge.net/projects/brightness-control/";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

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
        self.receiver = Some(rx);

        thread::spawn(move || {
            let status = fetch_update_status(&current);
            let _ = tx.send(status);
        });

        UpdateStatus::Checking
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
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);

    let mut response = match agent.get(VERSION_URL).call() {
        Ok(resp) => resp,
        Err(err) => {
            return UpdateStatus::Failed(format!("Unable to check for updates: {err}"));
        }
    };

    match response.body_mut().read_to_string() {
        Ok(body) => evaluate_remote_version(&body, current),
        Err(err) => UpdateStatus::Failed(format!("Failed to read update response: {err}")),
    }
}

/// Evaluates a raw remote version string against `current`.
pub(crate) fn evaluate_remote_version(raw: &str, current: &Version) -> UpdateStatus {
    match Version::parse(raw) {
        Ok(remote) if remote > *current => UpdateStatus::Available { latest: remote },
        Ok(_) => UpdateStatus::UpToDate,
        Err(err) => UpdateStatus::Failed(format!("Invalid remote version: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_remote_version_detects_newer_version() {
        let current = Version::new(2, 0, 0, None);
        assert_eq!(
            evaluate_remote_version("2.1.0\n", &current),
            UpdateStatus::Available {
                latest: Version::new(2, 1, 0, None),
            }
        );
    }

    #[test]
    fn evaluate_remote_version_reports_up_to_date_when_equal_or_older() {
        let current = Version::new(2, 0, 0, None);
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
        let current = Version::new(2, 0, 0, None);
        assert!(matches!(
            evaluate_remote_version("not-a-version", &current),
            UpdateStatus::Failed(_)
        ));
    }
}
