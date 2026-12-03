//! Backend abstraction for monitor discovery, brightness control, and update checks.

pub mod autostart;
pub mod ddc;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux_drm;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod mock;
pub mod updater;
#[cfg(windows)]
mod windows;

use std::fmt;

use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::domain::updater::{UpdateStatus, Version};

/// Error returned by a [`BrightnessBackend`] implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError {
    /// Human-readable error description.
    pub message: String,
}

impl BackendError {
    /// Creates a new `BackendError`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}

pub enum MonitorEvent {
    Scan(Result<Vec<MonitorInfo>, BackendError>),
    BrightnessWritten {
        id: MonitorId,
        request: u64,
        confirmed: Option<Brightness>,
        result: Result<(), BackendError>,
    },
}

/// Abstraction over platform brightness control and update services.
///
/// Real OS backends (DDC/CI, WMI, CoreGraphics) can implement this trait
/// without requiring any changes to the UI or application state layer.
pub trait BrightnessBackend {
    /// Returns an immediate startup inventory for an in-memory backend.
    fn initial_monitors(&self) -> Option<Vec<MonitorInfo>> {
        None
    }

    /// Receives results from background discovery and hardware writes.
    fn poll_monitor_event(&mut self) -> Result<Option<MonitorEvent>, BackendError> {
        Ok(None)
    }

    /// Sets brightness, returning a request ID for an asynchronous write.
    fn set_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Result<Option<u64>, BackendError>;

    /// Checks whether a newer application version is available.
    fn check_updates(&mut self, current: &Version) -> UpdateStatus;

    /// Polls for an asynchronous update check result, if supported by this backend.
    fn poll_update_status(&mut self) -> Option<UpdateStatus> {
        None
    }

    /// Returns `true` if this backend is the simulated mock backend.
    fn is_mock(&self) -> bool {
        false
    }

    /// Returns `true` if the app is currently configured to launch at OS startup.
    fn is_launch_at_startup_enabled(&self) -> bool {
        false
    }

    /// Enables or disables launch at OS startup.
    fn set_launch_at_startup(&mut self, _enabled: bool) -> Result<(), BackendError> {
        Ok(())
    }
}
