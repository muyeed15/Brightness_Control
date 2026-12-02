//! In-memory mock backend for UI development and testing.

use crate::backend::{BackendError, BrightnessBackend};
use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::domain::updater::{UpdateStatus, Version};

/// Simulated [`BrightnessBackend`] with 3 realistic monitors and cycled update states.
#[derive(Debug, Clone)]
pub struct MockBackend {
    monitors: Vec<MonitorInfo>,
    update_check_count: usize,
    launch_at_startup: bool,
}

impl MockBackend {
    /// Creates a `MockBackend` pre-populated with 3 mock displays.
    pub fn new() -> Self {
        Self {
            monitors: vec![
                MonitorInfo {
                    id: MonitorId::new("builtin-0"),
                    name: "Built-in Display".to_owned(),
                    is_primary: true,
                    brightness: Brightness::new(75),
                },
                MonitorInfo {
                    id: MonitorId::new("dp-1"),
                    name: "Dell U2723QE".to_owned(),
                    is_primary: false,
                    brightness: Brightness::new(65),
                },
                MonitorInfo {
                    id: MonitorId::new("hdmi-1"),
                    name: "LG UltraGear 27\"".to_owned(),
                    is_primary: false,
                    brightness: Brightness::new(80),
                },
            ],
            update_check_count: 0,
            launch_at_startup: false,
        }
    }
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl BrightnessBackend for MockBackend {
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>, BackendError> {
        Ok(self.monitors.clone())
    }

    fn set_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Result<(), BackendError> {
        let monitor = self
            .monitors
            .iter_mut()
            .find(|m| &m.id == id)
            .ok_or_else(|| BackendError::new(format!("Monitor '{id}' not found")))?;
        monitor.brightness = brightness;
        Ok(())
    }

    fn check_updates(&mut self, current: &Version) -> UpdateStatus {
        let status = match self.update_check_count % 3 {
            0 => UpdateStatus::UpToDate,
            1 => UpdateStatus::Available {
                latest: Version::new(current.major, current.minor + 1, 0, None),
            },
            _ => UpdateStatus::Failed(
                "Simulated network timeout while contacting GitHub Releases.".to_owned(),
            ),
        };
        self.update_check_count = self.update_check_count.wrapping_add(1);
        status
    }

    fn is_mock(&self) -> bool {
        true
    }

    fn is_launch_at_startup_enabled(&self) -> bool {
        self.launch_at_startup
    }

    fn set_launch_at_startup(&mut self, enabled: bool) -> Result<(), BackendError> {
        self.launch_at_startup = enabled;
        Ok(())
    }
}
