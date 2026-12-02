//! Top-level `eframe::App` coordinator wiring state, backend, and views.

use std::time::Duration;

use eframe::egui;

use crate::backend::BrightnessBackend;
use crate::backend::updater::DOWNLOAD_URL;
use crate::domain::settings::ThemeMode;
use crate::domain::updater::{UpdateStatus, Version};
use crate::state::app_state::{ActiveView, AppState};
use crate::ui::displays_view::DisplaysAction;
use crate::ui::footer::FooterAction;
use crate::ui::theme::{ThemePalette, apply_theme};
use crate::ui::updates_view::UpdatesAction;
use crate::ui::{displays_view, footer, settings_view, updates_view};

/// Root `eframe::App` implementation for Brightness Control.
pub struct BrightnessApp {
    state: AppState,
    backend: Box<dyn BrightnessBackend>,
    applied_theme: Option<ThemeMode>,
    home_height_fitted: bool,
    startup_error: Option<String>,
}

impl BrightnessApp {
    /// Creates a new `BrightnessApp` with the provided backend implementation.
    pub fn new(mut backend: Box<dyn BrightnessBackend>, cc: &eframe::CreationContext<'_>) -> Self {
        let monitors = backend.list_monitors().unwrap_or_default();
        let version = Version::new(2, 0, 0, None);
        let mut state = AppState::new(monitors, version);
        state.settings.launch_at_startup = backend.is_launch_at_startup_enabled();

        if !backend.is_mock() {
            let status = backend.check_updates(&state.current_version);
            state.set_update_status(status);
        }

        apply_theme(&cc.egui_ctx, state.settings.theme);

        Self {
            applied_theme: Some(state.settings.theme),
            state,
            backend,
            home_height_fitted: false,
            startup_error: None,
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

    fn handle_displays_action(&mut self, action: DisplaysAction) {
        match action {
            DisplaysAction::None => {}
            DisplaysAction::SelectMonitor(id) => {
                self.state.select_monitor(&id);
            }
            DisplaysAction::SetBrightness(id, brightness) => {
                if let Some((target_id, val)) = self.state.set_monitor_brightness(&id, brightness) {
                    let _ = self.backend.set_brightness(&target_id, val);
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
                if self.state.update_status != UpdateStatus::Checking {
                    let status = self.backend.check_updates(&self.state.current_version);
                    self.state.set_update_status(status);
                }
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
                if let Err(err) = open::that(DOWNLOAD_URL) {
                    eprintln!("Failed to open download URL '{DOWNLOAD_URL}': {err}");
                }
            }
            UpdatesAction::PreviewStatus(status) => {
                self.state.set_update_status(status);
            }
        }
    }
}

impl eframe::App for BrightnessApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.sync_theme_if_changed(ui.ctx());
        self.poll_updates(ui.ctx());

        let palette = ThemePalette::for_mode(self.state.settings.theme);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(palette.bg_window)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ui, |ui| match self.state.active_view {
                ActiveView::Display => {
                    let scope_resp = ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;

                        let display_action = displays_view::show(
                            ui,
                            &palette,
                            &self.state.monitors,
                            self.state.selected_monitor(),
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

                    if !self.home_height_fitted {
                        self.home_height_fitted = true;
                        let target_height = (scope_resp.response.rect.height() + 32.0).ceil();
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
                    );
                    self.handle_updates_action(action);
                }
            });
    }
}
