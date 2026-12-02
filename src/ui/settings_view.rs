//! Settings sub-view: startup toggle, theme selector, and About info.

use egui::{Align, CornerRadius, Layout, RichText, ScrollArea, Stroke, Ui, Vec2};

use crate::domain::settings::{AppSettings, ThemeMode};
use crate::domain::updater::Version;
use crate::ui::theme::{COMPACT_BUTTON_HEIGHT, CONTROL_RADIUS, ThemePalette};
use crate::ui::widgets::{action_button, card, toggle_switch};

/// Output returned by the Settings sub-view each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SettingsResult {
    /// Whether the user clicked `Back`.
    pub back: bool,
    /// New startup toggle value if changed by the user this frame.
    pub launch_at_startup_changed: Option<bool>,
}

/// Renders the Settings sub-view and returns a [`SettingsResult`].
pub fn show(
    ui: &mut Ui,
    palette: &ThemePalette,
    settings: &mut AppSettings,
    version: &Version,
    startup_error: Option<&str>,
) -> SettingsResult {
    let mut result = SettingsResult::default();

    ui.horizontal(|ui| {
        if action_button(ui, palette, "Back", false).clicked() {
            result.back = true;
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new("Settings")
                .size(16.0)
                .strong()
                .color(palette.text_primary),
        );
    });

    ui.add_space(8.0);

    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            show_preferences_card(ui, palette, settings, startup_error, &mut result);
            ui.add_space(10.0);
            show_about_card(ui, palette, version);
        });

    result
}

fn show_preferences_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    settings: &mut AppSettings,
    startup_error: Option<&str>,
    result: &mut SettingsResult,
) {
    card(ui, palette, |ui| {
        ui.label(
            RichText::new("Preferences")
                .size(14.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width((ui.available_width() - 56.0).max(140.0));
                ui.label(
                    RichText::new("Launch at Startup")
                        .size(13.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.label(
                    RichText::new("Automatically open Brightness Control when you sign in")
                        .size(11.5)
                        .color(palette.text_secondary),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if toggle_switch(ui, palette, &mut settings.launch_at_startup).changed() {
                    result.launch_at_startup_changed = Some(settings.launch_at_startup);
                }
            });
        });

        if let Some(err) = startup_error {
            ui.label(RichText::new(err).size(11.5).color(palette.danger));
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Appearance")
                        .size(13.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.label(
                    RichText::new("Switch between Dark and Light themes")
                        .size(11.5)
                        .color(palette.text_secondary),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for mode in [ThemeMode::Light, ThemeMode::Dark] {
                    let is_selected = settings.theme == mode;
                    let fill = if is_selected {
                        palette.accent
                    } else {
                        palette.bg_elevated
                    };
                    let text_color = if is_selected {
                        egui::Color32::WHITE
                    } else {
                        palette.text_secondary
                    };
                    let border = if is_selected {
                        palette.accent
                    } else {
                        palette.border_subtle
                    };

                    let btn = egui::Button::new(
                        RichText::new(mode.label())
                            .size(12.5)
                            .strong()
                            .color(text_color),
                    )
                    .fill(fill)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(CONTROL_RADIUS))
                    .min_size(Vec2::new(68.0, COMPACT_BUTTON_HEIGHT));

                    if ui.add(btn).clicked() {
                        settings.theme = mode;
                    }
                }
            });
        });
    });
}

fn show_about_card(ui: &mut Ui, palette: &ThemePalette, version: &Version) {
    card(ui, palette, |ui| {
        ui.label(
            RichText::new("About")
                .size(14.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(8.0);

        ui.label(
            RichText::new(format!("Brightness Control v{version}"))
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.label(
            RichText::new("Developed by Muyeed")
                .size(12.5)
                .color(palette.text_secondary),
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("GitHub:")
                    .size(12.0)
                    .color(palette.text_secondary),
            );
            ui.hyperlink_to(
                RichText::new("https://github.com/muyeed15/")
                    .size(12.0)
                    .color(palette.accent_text),
                "https://github.com/muyeed15/",
            );
        });

        ui.add_space(4.0);
        ui.label(
            RichText::new("License: MIT")
                .size(11.5)
                .color(palette.text_muted),
        );
    });
}
