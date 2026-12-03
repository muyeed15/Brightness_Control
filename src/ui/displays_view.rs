//! Main display view with monitor selector dropdown, brightness slider, and level readout.

use egui::{Align, DragValue, FontId, Layout, Response, RichText, TextStyle, Ui, Vec2};

use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{brightness_slider, card};

/// User actions emitted by the Displays view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplaysAction {
    /// No action taken this frame.
    None,
    /// User selected a different monitor from the dropdown.
    SelectMonitor(MonitorId),
    /// User changed the brightness slider for a monitor.
    SetBrightness(MonitorId, Brightness),
}

pub struct DisplayStatus {
    pub scanning: bool,
    pub discovery_failed: bool,
    pub write_failed: bool,
    pub pending_level: Option<Brightness>,
}

/// Renders the monitor selector card and returns any [`DisplaysAction`] triggered.
pub fn show(
    ui: &mut Ui,
    palette: &ThemePalette,
    monitors: &[MonitorInfo],
    selected: Option<&MonitorInfo>,
    status: DisplayStatus,
) -> DisplaysAction {
    if monitors.is_empty() {
        card(ui, palette, |ui| {
            if status.scanning {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Checking connected displays…")
                            .size(13.5)
                            .color(palette.text_secondary),
                    );
                });
            } else {
                let message = if status.discovery_failed {
                    "Could not detect displays."
                } else {
                    "No displays detected."
                };
                ui.label(
                    RichText::new(message)
                        .size(13.5)
                        .color(palette.text_secondary),
                );
            }
        });
        return DisplaysAction::None;
    }

    let labels = monitor_labels(monitors);
    let selected_label = selected
        .and_then(|monitor| {
            monitors
                .iter()
                .position(|candidate| candidate.id == monitor.id)
        })
        .map_or("No controllable displays", |index| labels[index].as_str());

    let mut action = DisplaysAction::None;
    card(ui, palette, |ui| {
        ui.scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.expansion = 0.0;
            widgets.hovered = widgets.inactive;
            widgets.active = widgets.inactive;
            widgets.open = widgets.inactive;

            egui::ComboBox::from_id_salt("monitor_selector")
                .width(ui.available_width())
                .selected_text(
                    RichText::new(selected_label)
                        .size(14.0)
                        .strong()
                        .color(palette.text_primary),
                )
                .show_ui(ui, |ui| {
                    let widgets = &mut ui.visuals_mut().widgets;
                    widgets.inactive.expansion = 0.0;
                    widgets.hovered = widgets.inactive;
                    widgets.active = widgets.inactive;

                    let choices = monitors.iter().zip(&labels);
                    for (item, label) in choices
                        .clone()
                        .filter(|(item, _)| item.brightness.level().is_some())
                    {
                        let is_selected = selected.is_some_and(|monitor| item.id == monitor.id);
                        if ui.selectable_label(is_selected, label).clicked() && !is_selected {
                            action = DisplaysAction::SelectMonitor(item.id.clone());
                        }
                    }

                    let mut unsupported = choices
                        .filter(|(item, _)| item.brightness.level().is_none())
                        .peekable();
                    if unsupported.peek().is_some() {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        if selected.is_some() {
                            ui.add(egui::Separator::default().spacing(2.0));
                        }
                        ui.label(
                            RichText::new("Unsupported Monitor")
                                .size(11.5)
                                .strong()
                                .color(palette.text_secondary),
                        );
                        for (_, label) in unsupported {
                            ui.add_enabled(false, egui::Button::selectable(false, label));
                        }
                    }
                });
        });

        let Some((monitor, level)) =
            selected.and_then(|monitor| monitor.brightness.level().map(|level| (monitor, level)))
        else {
            return;
        };

        ui.add_space(2.0);
        let mut value = status.pending_level.unwrap_or(level).value();
        let changed = ui
            .push_id(&monitor.id, |ui| show_brightness(ui, palette, &mut value))
            .inner;
        if changed && action == DisplaysAction::None {
            action = DisplaysAction::SetBrightness(monitor.id.clone(), Brightness::new(value));
        }
        if status.write_failed {
            ui.label(
                RichText::new("Could not adjust brightness.")
                    .size(12.5)
                    .color(palette.danger),
            );
        }
    });

    action
}

fn show_brightness(ui: &mut Ui, palette: &ThemePalette, value: &mut u8) -> bool {
    let slider = ui
        .horizontal(|ui| {
            let label = ui.label(
                RichText::new("Brightness:")
                    .size(16.0)
                    .strong()
                    .color(palette.accent_text),
            );
            ui.add_space(6.0);
            brightness_slider(ui, palette, value).labelled_by(label.id)
        })
        .inner;

    ui.add_space(2.0);
    let level = ui
        .horizontal(|ui| {
            let label = ui.label(
                RichText::new("Level:")
                    .size(16.0)
                    .strong()
                    .color(palette.text_secondary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                brightness_readout(ui, palette, value).labelled_by(label.id)
            })
            .inner
        })
        .inner;

    slider.changed() || level.changed()
}

fn brightness_readout(ui: &mut Ui, palette: &ThemePalette, value: &mut u8) -> Response {
    let style = ui.style_mut();
    style.visuals.button_frame = false;
    style.visuals.override_text_color = Some(palette.text_primary);
    style.spacing.interact_size.y = 0.0;
    style.drag_value_text_style = TextStyle::Monospace;
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(22.0));
    ui.add(
        DragValue::new(value)
            .range(0..=100)
            .min_size(Vec2::ZERO)
            .custom_formatter(|value, _| format!("{value:.0}%"))
            .custom_parser(|value| value.trim().trim_end_matches('%').trim_end().parse().ok()),
    )
}

/// Keep repeated model names distinct across both selector groups.
fn monitor_labels(monitors: &[MonitorInfo]) -> Vec<String> {
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let matching = monitors
                .iter()
                .filter(|item| item.name == monitor.name)
                .count();
            if matching == 1 {
                return monitor.name.clone();
            }
            let position = monitors[..=index]
                .iter()
                .filter(|item| item.name == monitor.name)
                .count();
            format!("{} ({position})", monitor.name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::monitor::BrightnessControl;
    use crate::domain::settings::ThemeMode;

    #[test]
    fn the_level_readout_accepts_a_typed_percentage() {
        let context = egui::Context::default();
        let palette = ThemePalette::for_mode(ThemeMode::Dark);
        let mut value = 75;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                brightness_readout(ui, &palette, &mut value).request_focus();
            })
            .textures_delta
            .clear();
        context
            .run_ui(egui::RawInput::default(), |ui| {
                assert!(brightness_readout(ui, &palette, &mut value).has_focus());
            })
            .textures_delta
            .clear();

        let input = egui::RawInput {
            events: vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
                egui::Event::Text("42%".to_owned()),
            ],
            ..Default::default()
        };
        context
            .run_ui(input, |ui| {
                assert!(brightness_readout(ui, &palette, &mut value).changed());
            })
            .textures_delta
            .clear();
        assert_eq!(value, 42);
    }

    #[test]
    fn duplicate_model_names_are_distinct_even_across_availability_groups() {
        let monitors = [
            ("first", "External Display", BrightnessControl::Unavailable),
            (
                "second",
                "External Display",
                BrightnessControl::Available(Brightness::new(70)),
            ),
            (
                "third",
                "Built-in Display",
                BrightnessControl::Available(Brightness::new(50)),
            ),
        ]
        .map(|(id, name, brightness)| MonitorInfo {
            id: MonitorId::new(id),
            name: name.to_owned(),
            is_primary: false,
            brightness,
        });

        assert_eq!(
            monitor_labels(&monitors),
            [
                "External Display (1)",
                "External Display (2)",
                "Built-in Display"
            ]
        );
    }
}
