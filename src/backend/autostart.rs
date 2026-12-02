//! Cross-platform Launch at Startup manager (macOS, Windows, and Linux).

use auto_launch::{AutoLaunch, AutoLaunchBuilder};

use crate::backend::BackendError;

const APP_NAME: &str = "Brightness Control";

/// Manages OS login/startup registration across macOS, Windows, and Linux.
pub struct AutoStartManager {
    inner: Option<AutoLaunch>,
}

impl AutoStartManager {
    /// Initializes an `AutoStartManager` for the current executable path.
    pub fn new() -> Self {
        let inner = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .and_then(|exe_path| build_auto_launch(APP_NAME, &exe_path).ok());
        Self { inner }
    }

    /// Returns `true` if the application is currently registered to launch at startup.
    pub fn is_enabled(&self) -> bool {
        self.inner
            .as_ref()
            .and_then(|al| al.is_enabled().ok())
            .unwrap_or(false)
    }

    /// Enables or disables launch at startup in the OS configuration.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), BackendError> {
        let Some(al) = &self.inner else {
            return Err(BackendError::new(
                "Unable to resolve executable path for startup registration",
            ));
        };

        let result = if enabled { al.enable() } else { al.disable() };
        result.map_err(|err| BackendError::new(format!("Startup registration failed: {err}")))
    }
}

impl Default for AutoStartManager {
    fn default() -> Self {
        Self::new()
    }
}

fn build_auto_launch(app_name: &str, app_path: &str) -> Result<AutoLaunch, auto_launch::Error> {
    AutoLaunchBuilder::new()
        .set_app_name(app_name)
        .set_app_path(app_path)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_auto_launch_for_valid_path() {
        let result = build_auto_launch("Brightness Control", "/tmp/brightness-control");
        assert!(result.is_ok());
    }
}
