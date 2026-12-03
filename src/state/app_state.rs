//! Central application state and pure state-transition logic.

use crate::domain::monitor::{Brightness, BrightnessControl, MonitorId, MonitorInfo};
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

    /// Replaces the inventory and keeps the selection if it is still present.
    pub fn replace_monitors(&mut self, monitors: Vec<MonitorInfo>) {
        if !monitors.iter().any(|monitor| {
            Some(&monitor.id) == self.selected_monitor_id.as_ref()
                && monitor.brightness.level().is_some()
        }) {
            self.selected_monitor_id = Self::default_selected_id(&monitors);
        }
        self.monitors = monitors;
    }

    /// Selects a controllable monitor by ID and switches to the display view.
    pub fn select_monitor(&mut self, id: &MonitorId) -> bool {
        if self
            .monitors
            .iter()
            .any(|m| &m.id == id && m.brightness.level().is_some())
        {
            self.selected_monitor_id = Some(id.clone());
            self.active_view = ActiveView::Display;
            true
        } else {
            false
        }
    }

    /// Returns the selected controllable monitor or the best available fallback.
    pub fn selected_monitor(&self) -> Option<&MonitorInfo> {
        self.selected_monitor_id
            .as_ref()
            .and_then(|id| {
                self.monitors
                    .iter()
                    .find(|m| &m.id == id && m.brightness.level().is_some())
            })
            .or_else(|| Self::default_monitor(&self.monitors))
    }

    pub fn mark_monitor_unavailable(&mut self, id: &MonitorId) {
        if let Some(monitor) = self.monitors.iter_mut().find(|monitor| &monitor.id == id) {
            monitor.brightness = BrightnessControl::Unavailable;
            if self.selected_monitor_id.as_ref() == Some(id) {
                self.selected_monitor_id = Self::default_selected_id(&self.monitors);
            }
        }
    }

    /// Updates a single monitor's brightness.
    ///
    /// Returns the update if the monitor supports brightness control.
    pub fn set_monitor_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Option<(MonitorId, Brightness)> {
        let monitor = self.monitors.iter_mut().find(|m| &m.id == id)?;
        let BrightnessControl::Available(level) = &mut monitor.brightness else {
            return None;
        };
        *level = brightness;
        Some((monitor.id.clone(), brightness))
    }

    /// Updates the current update status.
    pub fn set_update_status(&mut self, status: UpdateStatus) {
        self.update_status = status;
    }

    fn default_selected_id(monitors: &[MonitorInfo]) -> Option<MonitorId> {
        Self::default_monitor(monitors).map(|m| m.id.clone())
    }

    fn default_monitor(monitors: &[MonitorInfo]) -> Option<&MonitorInfo> {
        let mut available = monitors.iter().filter(|m| m.brightness.level().is_some());
        let first = available.next()?;
        if first.is_primary {
            Some(first)
        } else {
            available.find(|m| m.is_primary).or(Some(first))
        }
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
                brightness: BrightnessControl::Available(Brightness::new(70)),
            },
            MonitorInfo {
                id: MonitorId::new("dp-1"),
                name: "Dell U2723QE".to_owned(),
                is_primary: false,
                brightness: BrightnessControl::Available(Brightness::new(50)),
            },
            MonitorInfo {
                id: MonitorId::new("hdmi-1"),
                name: "LG UltraGear 27\"".to_owned(),
                is_primary: false,
                brightness: BrightnessControl::Available(Brightness::new(90)),
            },
        ]
    }

    fn make_state() -> AppState {
        AppState::new(sample_monitors(), Version::new(2, 0, 0))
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
            state.selected_monitor().map(|m| &m.brightness),
            Some(&BrightnessControl::Available(Brightness::new(50)))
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
        assert_eq!(
            state.monitors[0].brightness,
            BrightnessControl::Available(Brightness::new(70))
        );
        assert_eq!(
            state.monitors[1].brightness,
            BrightnessControl::Available(Brightness::new(88))
        );
        assert_eq!(
            state.monitors[2].brightness,
            BrightnessControl::Available(Brightness::new(90))
        );
    }

    #[test]
    fn initializes_gracefully_with_empty_monitors() {
        let mut state = AppState::new(Vec::new(), Version::new(2, 0, 0));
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

    #[test]
    fn unavailable_monitors_are_neither_selected_nor_adjusted() {
        let mut state = make_state();
        let id = MonitorId::new("dp-1");
        assert!(state.select_monitor(&id));
        state.mark_monitor_unavailable(&id);

        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("builtin-0")));
        assert!(!state.select_monitor(&id));
        assert!(
            state
                .set_monitor_brightness(&id, Brightness::new(88))
                .is_none()
        );
        assert_eq!(state.monitors[1].brightness, BrightnessControl::Unavailable);
    }

    #[test]
    fn discovery_prefers_a_controllable_display_over_an_unavailable_primary() {
        let mut monitors = sample_monitors();
        monitors[0].brightness = BrightnessControl::Unavailable;
        let state = AppState::new(monitors, Version::new(2, 0, 0));
        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("dp-1")));
    }

    #[test]
    fn unsupported_only_inventory_stays_visible_without_a_selection() {
        let mut monitors = sample_monitors();
        for monitor in &mut monitors {
            monitor.brightness = BrightnessControl::Unavailable;
        }
        let state = AppState::new(monitors, Version::new(2, 0, 0));
        assert_eq!(state.monitors.len(), 3);
        assert!(state.selected_monitor().is_none());
    }

    #[test]
    fn replacement_falls_back_to_primary_after_disconnect() {
        let mut state = make_state();
        state.select_monitor(&MonitorId::new("dp-1"));
        let mut monitors = sample_monitors();
        monitors.remove(1);
        state.replace_monitors(monitors);

        assert_eq!(state.selected_monitor_id, Some(MonitorId::new("builtin-0")));
    }
}
