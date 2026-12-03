//! Top-level `eframe::App` coordinator wiring state, backend, and views.

use std::collections::{HashMap, HashSet};
use std::time::Duration;
use std::{io, thread::JoinHandle};

use eframe::egui;

use crate::backend::updater::DOWNLOAD_URL;
use crate::backend::{BackendError, BrightnessBackend, MonitorEvent};
use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::domain::settings::ThemeMode;
use crate::domain::updater::{UpdateStatus, Version};
use crate::state::app_state::{ActiveView, AppState};
use crate::ui::displays_view::DisplaysAction;
use crate::ui::footer::FooterAction;
use crate::ui::theme::{ThemePalette, apply_theme};
use crate::ui::updates_view::{DownloadStatus, UpdatesAction};
use crate::ui::{displays_view, footer, settings_view, updates_view};

/// Root `eframe::App` implementation for Brightness Control.
pub struct BrightnessApp {
    state: AppState,
    backend: Box<dyn BrightnessBackend>,
    applied_theme: Option<ThemeMode>,
    home_height_fitted: bool,
    startup_error: Option<String>,
    scanning: bool,
    discovery_failed: bool,
    pending_writes: HashMap<MonitorId, PendingWrite>,
    write_errors: HashSet<MonitorId>,
    download: Option<JoinHandle<io::Result<()>>>,
    download_failed: bool,
}

struct PendingWrite {
    request: u64,
    level: Brightness,
}

impl BrightnessApp {
    /// Creates a new `BrightnessApp` with the provided backend implementation.
    pub fn new(mut backend: Box<dyn BrightnessBackend>, ctx: &egui::Context) -> Self {
        let version = Version::parse(env!("CARGO_PKG_VERSION"))
            .expect("Cargo package version is valid SemVer");
        let monitors = backend.initial_monitors();
        let scanning = monitors.is_none();
        let mut state = AppState::new(monitors.unwrap_or_default(), version);
        state.settings.launch_at_startup = backend.is_launch_at_startup_enabled();

        if !backend.is_mock() {
            let status = backend.check_updates(&state.current_version);
            state.set_update_status(status);
        }

        apply_theme(ctx, state.settings.theme);

        Self {
            applied_theme: Some(state.settings.theme),
            state,
            backend,
            home_height_fitted: false,
            startup_error: None,
            scanning,
            discovery_failed: false,
            pending_writes: HashMap::new(),
            write_errors: HashSet::new(),
            download: None,
            download_failed: false,
        }
    }

    fn sync_theme_if_changed(&mut self, ctx: &egui::Context) {
        if self.applied_theme != Some(self.state.settings.theme) {
            apply_theme(ctx, self.state.settings.theme);
            self.applied_theme = Some(self.state.settings.theme);
        }
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        if let Some(status) = self.backend.poll_update_status() {
            self.state.set_update_status(status);
        }
        if self.state.update_status == UpdateStatus::Checking {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn finish_scan(&mut self, result: Result<Vec<MonitorInfo>, BackendError>) {
        self.scanning = false;
        match result {
            Ok(monitors) => self.state.replace_monitors(monitors),
            Err(error) => {
                eprintln!("Display discovery failed: {error}");
                self.discovery_failed = true;
            }
        }
    }

    fn poll_monitors(&mut self) {
        if !self.scanning && self.pending_writes.is_empty() {
            return;
        }
        loop {
            match self.backend.poll_monitor_event() {
                Ok(Some(MonitorEvent::Scan(result))) => self.finish_scan(result),
                Ok(Some(MonitorEvent::BrightnessWritten {
                    id,
                    request,
                    confirmed,
                    result,
                })) => {
                    self.record_brightness_write(id, request, confirmed, result.is_err());
                }
                Ok(None) => break,
                Err(error) => {
                    if self.scanning {
                        self.finish_scan(Err(error));
                    } else {
                        eprintln!("Display worker stopped: {error}");
                        self.write_errors
                            .extend(self.pending_writes.drain().map(|(id, _)| id));
                    }
                    break;
                }
            }
        }
    }

    fn record_brightness_write(
        &mut self,
        id: MonitorId,
        request: u64,
        confirmed: Option<Brightness>,
        failed: bool,
    ) {
        if let Some(level) = confirmed {
            self.state.set_monitor_brightness(&id, level);
        } else if failed {
            self.state.mark_monitor_unavailable(&id);
        }

        if self
            .pending_writes
            .get(&id)
            .is_some_and(|pending| pending.request == request)
        {
            self.pending_writes.remove(&id);
            if failed {
                self.write_errors.insert(id);
            }
        }
    }

    fn handle_displays_action(&mut self, action: DisplaysAction) {
        match action {
            DisplaysAction::None => {}
            DisplaysAction::SelectMonitor(id) => {
                self.state.select_monitor(&id);
            }
            DisplaysAction::SetBrightness(id, brightness) => {
                if !self
                    .state
                    .monitors
                    .iter()
                    .any(|monitor| monitor.id == id && monitor.brightness.level().is_some())
                {
                    return;
                }
                match self.backend.set_brightness(&id, brightness) {
                    Ok(request) => {
                        self.write_errors.remove(&id);
                        if let Some(request) = request {
                            self.pending_writes.insert(
                                id,
                                PendingWrite {
                                    request,
                                    level: brightness,
                                },
                            );
                        } else {
                            self.state.set_monitor_brightness(&id, brightness);
                        }
                    }
                    Err(error) => {
                        eprintln!("Brightness request failed for '{id}': {error}");
                        self.write_errors.insert(id);
                    }
                }
            }
        }
    }

    fn handle_footer_action(&mut self, action: FooterAction) {
        match action {
            FooterAction::None => {}
            FooterAction::OpenSettings => {
                self.state.active_view = ActiveView::Settings;
            }
            FooterAction::OpenUpdates => {
                self.state.active_view = ActiveView::Updates;
            }
        }
    }

    fn handle_updates_action(&mut self, action: UpdatesAction) {
        match action {
            UpdatesAction::None => {}
            UpdatesAction::Back => {
                self.state.active_view = ActiveView::Display;
            }
            UpdatesAction::CheckForUpdates => {
                let status = self.backend.check_updates(&self.state.current_version);
                self.state.set_update_status(status);
            }
            UpdatesAction::Download => {
                if self.download.is_none() {
                    self.download = Some(open::that_in_background(DOWNLOAD_URL));
                    self.download_failed = false;
                }
            }
            UpdatesAction::PreviewStatus(status) => {
                self.state.set_update_status(status);
            }
        }
    }

    fn poll_download(&mut self) {
        if let Some(download) = self.download.take() {
            if !download.is_finished() {
                self.download = Some(download);
                return;
            }
            self.download_failed = match download.join() {
                Ok(Ok(())) => false,
                Ok(Err(error)) => {
                    eprintln!("Could not open the download page: {error}");
                    true
                }
                Err(_) => true,
            };
        }
    }
}

impl eframe::App for BrightnessApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.sync_theme_if_changed(ui.ctx());
        self.poll_updates(ui.ctx());
        self.poll_monitors();
        self.poll_download();

        let palette = ThemePalette::for_mode(self.state.settings.theme);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(palette.bg_window)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ui, |ui| match self.state.active_view {
                ActiveView::Display => {
                    let scroll = egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;

                        let selected = self.state.selected_monitor();
                        let write_failed =
                            selected.is_some_and(|monitor| self.write_errors.contains(&monitor.id));
                        let display_action = displays_view::show(
                            ui,
                            &palette,
                            &self.state.monitors,
                            selected,
                            displays_view::DisplayStatus {
                                scanning: self.scanning,
                                discovery_failed: self.discovery_failed,
                                write_failed,
                                pending_level: selected
                                    .and_then(|monitor| self.pending_writes.get(&monitor.id))
                                    .map(|pending| pending.level),
                            },
                        );
                        self.handle_displays_action(display_action);

                        let footer_action = footer::show(
                            ui,
                            &palette,
                            &self.state.current_version,
                            &self.state.update_status,
                        );
                        self.handle_footer_action(footer_action);
                    });

                    if !self.home_height_fitted && !self.scanning {
                        self.home_height_fitted = true;
                        let target_height = (scroll.content_size.y + 32.0).ceil();
                        let current_size = ui.ctx().content_rect().size();
                        if (current_size.y - target_height).abs() > 1.0 {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(
                                egui::vec2(current_size.x.max(440.0), target_height),
                            ));
                        }
                    }
                }
                ActiveView::Settings => {
                    let result = settings_view::show(
                        ui,
                        &palette,
                        &mut self.state.settings,
                        &self.state.current_version,
                        self.startup_error.as_deref(),
                    );
                    if let Some(enabled) = result.launch_at_startup_changed {
                        match self.backend.set_launch_at_startup(enabled) {
                            Ok(()) => self.startup_error = None,
                            Err(err) => {
                                self.startup_error = Some(err.to_string());
                                self.state.settings.launch_at_startup =
                                    self.backend.is_launch_at_startup_enabled();
                            }
                        }
                    }
                    if result.back {
                        self.state.active_view = ActiveView::Display;
                    }
                }
                ActiveView::Updates => {
                    let action = updates_view::show(
                        ui,
                        &palette,
                        &self.state.current_version,
                        &self.state.update_status,
                        self.backend.is_mock(),
                        if self.download.is_some() {
                            DownloadStatus::Opening
                        } else if self.download_failed {
                            DownloadStatus::Failed
                        } else {
                            DownloadStatus::Idle
                        },
                    );
                    self.handle_updates_action(action);
                }
            });

        if self.scanning || !self.pending_writes.is_empty() || self.download.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;

    #[test]
    fn opening_updates_keeps_the_completed_check_result() {
        let mut app = BrightnessApp::new(Box::new(MockBackend::new()), &egui::Context::default());
        let status = UpdateStatus::Available {
            latest: Version::new(3, 0, 0),
        };
        app.state.set_update_status(status.clone());

        app.handle_footer_action(FooterAction::OpenUpdates);

        assert_eq!(app.state.active_view, ActiveView::Updates);
        assert_eq!(app.state.update_status, status);
    }

    #[test]
    fn hardware_acknowledgement_keeps_a_newer_slider_request_pending() {
        let mut app = BrightnessApp::new(Box::new(MockBackend::new()), &egui::Context::default());
        let id = app.state.selected_monitor().unwrap().id.clone();
        let confirmed = Brightness::new(60);
        app.pending_writes.insert(
            id.clone(),
            PendingWrite {
                request: 2,
                level: Brightness::new(80),
            },
        );

        app.record_brightness_write(id.clone(), 1, Some(confirmed), false);
        assert_eq!(
            app.state.selected_monitor().unwrap().brightness.level(),
            Some(confirmed)
        );
        assert_eq!(app.pending_writes[&id].level, Brightness::new(80));

        app.record_brightness_write(id.clone(), 2, Some(confirmed), true);
        assert!(app.pending_writes.is_empty());
        assert!(app.write_errors.contains(&id));
        assert_eq!(
            app.state.selected_monitor().unwrap().brightness.level(),
            Some(confirmed)
        );
    }
}
