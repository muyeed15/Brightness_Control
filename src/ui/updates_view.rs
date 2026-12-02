//! Updates sub-view: version info, update check trigger, and download action.

use egui::{Align, CornerRadius, Layout, RichText, ScrollArea, Stroke, Ui, Vec2};

use crate::domain::updater::{UpdateStatus, Version};
use crate::ui::theme::{COMPACT_BUTTON_HEIGHT, CONTROL_RADIUS, ThemePalette};
use crate::ui::widgets::{action_button, card, status_badge};

/// User actions emitted by the Updates sub-view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatesAction {
    /// No action taken this frame.
    None,
    /// Return to the main display view.
    Back,
    /// Trigger an update check via the backend.
    CheckForUpdates,
    /// Open the project download page in the default browser.
    Download,
    /// Preview a specific [`UpdateStatus`] directly in the UI (mock mode only).
    PreviewStatus(UpdateStatus),
}

/// Renders the Updates sub-view and returns any [`UpdatesAction`] triggered.
pub fn show(
    ui: &mut Ui,
    palette: &ThemePalette,
    current_version: &Version,
    status: &UpdateStatus,
    is_mock: bool,
) -> UpdatesAction {
    let mut action = UpdatesAction::None;

    ui.horizontal(|ui| {
        if action_button(ui, palette, "Back", false).clicked() {
            action = UpdatesAction::Back;
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new("Updates")
                .size(16.0)
                .strong()
                .color(palette.text_primary),
        );
    });

    ui.add_space(8.0);

    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            show_version_card(ui, palette, current_version, status, &mut action);
            if is_mock {
                ui.add_space(10.0);
                show_preview_card(ui, palette, current_version, status, &mut action);
            }
        });

    action
}

fn show_version_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    current_version: &Version,
    status: &UpdateStatus,
    action: &mut UpdatesAction,
) {
    card(ui, palette, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width((ui.available_width() - 160.0).max(140.0));
                ui.label(
                    RichText::new("Software Updates")
                        .size(14.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.label(
                    RichText::new(format!("Current version: {current_version}"))
                        .size(12.5)
                        .color(palette.text_secondary),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, palette, "Check for Updates", true).clicked() {
                    *action = UpdatesAction::CheckForUpdates;
                }
            });
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(10.0);

        render_status_panel(ui, palette, current_version, status, action);
    });
}

fn render_status_panel(
    ui: &mut Ui,
    palette: &ThemePalette,
    current_version: &Version,
    status: &UpdateStatus,
    action: &mut UpdatesAction,
) {
    match status {
        UpdateStatus::Idle => {
            status_badge(ui, "Ready", palette.bg_elevated, palette.text_secondary);
            ui.add_space(4.0);
            ui.label(
                RichText::new("Click \"Check for Updates\" to query the latest release.")
                    .size(12.5)
                    .color(palette.text_secondary),
            );
        }
        UpdateStatus::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Checking for updates...")
                        .size(13.0)
                        .strong()
                        .color(palette.info),
                );
            });
        }
        UpdateStatus::UpToDate => {
            status_badge(ui, "Up to date", palette.success_bg, palette.success);
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "You are running the latest version ({current_version})."
                ))
                .size(12.5)
                .color(palette.text_secondary),
            );
        }
        UpdateStatus::Available { latest } => {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 110.0).max(160.0));
                    status_badge(
                        ui,
                        "Update Available",
                        palette.accent_bg,
                        palette.accent_text,
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Version {latest} is available (current: {current_version})."
                        ))
                        .size(13.0)
                        .strong()
                        .color(palette.text_primary),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, palette, "Download", true).clicked() {
                        *action = UpdatesAction::Download;
                    }
                });
            });
        }
        UpdateStatus::Failed(reason) => {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 96.0).max(160.0));
                    status_badge(ui, "Connection Failed", palette.danger_bg, palette.danger);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(reason)
                            .size(12.5)
                            .color(palette.text_secondary),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, palette, "Retry", false).clicked() {
                        *action = UpdatesAction::CheckForUpdates;
                    }
                });
            });
        }
    }
}

fn show_preview_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    current_version: &Version,
    current_status: &UpdateStatus,
    action: &mut UpdatesAction,
) {
    card(ui, palette, |ui| {
        ui.label(
            RichText::new("Preview Update States")
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.label(
            RichText::new("Cycle or inspect every UpdateStatus UI state without network calls.")
                .size(11.5)
                .color(palette.text_secondary),
        );
        ui.add_space(8.0);

        let previews = [
            ("Up to Date", UpdateStatus::UpToDate),
            (
                "Update Available",
                UpdateStatus::Available {
                    latest: Version::new(current_version.major, current_version.minor + 1, 0, None),
                },
            ),
            (
                "Connection Failed",
                UpdateStatus::Failed("Unable to reach GitHub Releases (simulated).".to_owned()),
            ),
            ("Checking", UpdateStatus::Checking),
            ("Idle", UpdateStatus::Idle),
        ];

        ui.horizontal_wrapped(|ui| {
            for (label, target) in previews {
                let is_active = *current_status == target;
                let fill = if is_active {
                    palette.accent_bg
                } else {
                    palette.bg_elevated
                };
                let border = if is_active {
                    palette.accent
                } else {
                    palette.border_subtle
                };
                let text_color = if is_active {
                    palette.accent_text
                } else {
                    palette.text_secondary
                };

                let btn = egui::Button::new(RichText::new(label).size(12.0).color(text_color))
                    .fill(fill)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(CONTROL_RADIUS))
                    .min_size(Vec2::new(0.0, COMPACT_BUTTON_HEIGHT));

                if ui.add(btn).clicked() {
                    *action = UpdatesAction::PreviewStatus(target);
                }
            }
        });
    });
}
