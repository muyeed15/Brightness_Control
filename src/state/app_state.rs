//! Central application state and pure state-transition logic.

use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::domain::settings::AppSettings;
use crate::domain::updater::{UpdateStatus, Version};

/// Active view shown in the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ActiveView {
    /// Selected monitor brightness control.
    #[default]
    Display,
    /// Application preferences and metadata sub-view.
    Settings,
    /// Version and update check sub-view.
    Updates,
}

/// Central UI/application state, independent of `egui`.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Currently active view (display control or sub-view).
    pub active_view: ActiveView,
    /// Discovered monitors and their current UI state.
    pub monitors: Vec<MonitorInfo>,
    /// Currently selected monitor ID shown in the display view.
    pub selected_monitor_id: Option<MonitorId>,
    /// User preferences.
    pub settings: AppSettings,
    /// Current application version.
    pub current_version: Version,
    /// Current update check state.
    pub update_status: UpdateStatus,
}

impl AppState {
    /// Initializes `AppState` from an initial list of monitors and version.
    pub fn new(monitors: Vec<MonitorInfo>, current_version: Version) -> Self {
        let selected_monitor_id = Self::default_selected_id(&monitors);
        Self {
            active_view: ActiveView::Display,
            monitors,
            selected_monitor_id,
            settings: AppSettings::default(),
            current_version,
            update_status: UpdateStatus::Idle,
        }
    }

    /// Selects a monitor by ID if it exists and switches to the display view.
    pub fn select_monitor(&mut self, id: &MonitorId) -> bool {
        if self.monitors.iter().any(|m| &m.id == id) {
            self.selected_monitor_id = Some(id.clone());
            self.active_view = ActiveView::Display;
            true
        } else {
            false
        }
    }

    /// Returns the currently selected monitor, falling back to the primary or first display.
    pub fn selected_monitor(&self) -> Option<&MonitorInfo> {
        self.selected_monitor_id
            .as_ref()
            .and_then(|id| self.monitors.iter().find(|m| &m.id == id))
            .or_else(|| {
                self.monitors
                    .iter()
                    .find(|m| m.is_primary)
                    .or_else(|| self.monitors.first())
            })
    }

    /// Updates a single monitor's brightness.
    ///
    /// Returns `Some((id, brightness))` if the monitor exists, or `None` otherwise.
    pub fn set_monitor_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Option<(MonitorId, Brightness)> {
        let monitor = self.monitors.iter_mut().find(|m| &m.id == id)?;
        monitor.brightness = brightness;
        Some((monitor.id.clone(), brightness))
    }

    /// Updates the current update status.
    pub fn set_update_status(&mut self, status: UpdateStatus) {
        self.update_status = status;
    }

    fn default_selected_id(monitors: &[MonitorInfo]) -> Option<MonitorId> {
        monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first())
            .map(|m| m.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_monitors() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo {
                id: MonitorId::new("builtin-0"),
                name: "Built-in Display".to_owned(),
                is_primary: true,
                brightness: Brightness::new(70),
            },
            MonitorInfo {
                id: MonitorId::new("dp-1"),
                name: "Dell U2723QE".to_owned(),
                is_primary: false,
                brightness: Brightness::new(50),
            },
            MonitorInfo {
                id: MonitorId::new("hdmi-1"),
                name: "LG UltraGear 27\"".to_owned(),
                is_primary: false,
                brightness: Brightness::new(90),
            },
        ]
    }

    fn make_state() -> AppState {
        AppState::new(sample_monitors(), Version::new(2, 0, 0, None))
    }

    #[test]
    fn initializes_with_primary_monitor_selected() {
        let state = make_state();
        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("builtin-0")));
        assert_eq!(state.active_view, ActiveView::Display);
        assert_eq!(
            state.selected_monitor().map(|m| m.name.as_str()),
            Some("Built-in Display")
        );
    }

    #[test]
    fn select_monitor_switches_selected_display_and_view() {
        let mut state = make_state();
        state.active_view = ActiveView::Settings;

        let changed = state.select_monitor(&MonitorId::new("dp-1"));

        assert!(changed);
        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("dp-1")));
        assert_eq!(state.active_view, ActiveView::Display);
        assert_eq!(
            state.selected_monitor().map(|m| m.brightness.value()),
            Some(50)
        );
    }

    #[test]
    fn select_monitor_ignores_unknown_id() {
        let mut state = make_state();
        let changed = state.select_monitor(&MonitorId::new("nonexistent"));

        assert!(!changed);
        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("builtin-0")));
    }

    #[test]
    fn set_monitor_brightness_updates_target_monitor_only() {
        let mut state = make_state();
        let update = state.set_monitor_brightness(&MonitorId::new("dp-1"), Brightness::new(88));

        assert_eq!(update, Some((MonitorId::new("dp-1"), Brightness::new(88))));
        assert_eq!(state.monitors[0].brightness.value(), 70);
        assert_eq!(state.monitors[1].brightness.value(), 88);
        assert_eq!(state.monitors[2].brightness.value(), 90);
    }

    #[test]
    fn initializes_gracefully_with_empty_monitors() {
        let mut state = AppState::new(Vec::new(), Version::new(2, 0, 0, None));
        assert!(state.selected_monitor_id.is_none());
        assert!(state.selected_monitor().is_none());
        assert!(
            state
                .set_monitor_brightness(&MonitorId::new("missing"), Brightness::new(50))
                .is_none()
        );
    }

    #[test]
    fn selected_monitor_falls_back_when_selected_id_is_missing() {
        let mut state = make_state();
        state.selected_monitor_id = Some(MonitorId::new("removed"));
        assert_eq!(
            state.selected_monitor().map(|m| m.id.as_str()),
            Some("builtin-0")
        );
    }
}
