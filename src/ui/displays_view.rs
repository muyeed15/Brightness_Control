//! Main display view with monitor selector dropdown, brightness slider, and level readout.

use egui::{Align, Layout, RichText, Ui};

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

/// Renders the monitor selector card and returns any [`DisplaysAction`] triggered.
pub fn show(
    ui: &mut Ui,
    palette: &ThemePalette,
    monitors: &[MonitorInfo],
    selected: Option<&MonitorInfo>,
) -> DisplaysAction {
    let Some(monitor) = selected else {
        card(ui, palette, |ui| {
            ui.label(
                RichText::new(
                    "No DDC/CI monitors detected. Enable DDC/CI in your monitor's OSD or run with --mock.",
                )
                .size(13.5)
                .color(palette.text_secondary),
            );
        });
        return DisplaysAction::None;
    };

    let mut action = DisplaysAction::None;

    card(ui, palette, |ui| {
        ui.scope(|ui| {
            let mut inactive = ui.style().visuals.widgets.inactive;
            inactive.expansion = 0.0;
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive = inactive;
            visuals.widgets.hovered = inactive;
            visuals.widgets.active = inactive;
            visuals.widgets.open = inactive;

            egui::ComboBox::from_id_salt("monitor_selector")
                .width(ui.available_width())
                .selected_text(
                    RichText::new(&monitor.name)
                        .size(14.0)
                        .strong()
                        .color(palette.text_primary),
                )
                .show_ui(ui, |ui| {
                    let mut popup_inactive = ui.style().visuals.widgets.inactive;
                    popup_inactive.expansion = 0.0;
                    let popup_visuals = &mut ui.style_mut().visuals;
                    popup_visuals.widgets.inactive = popup_inactive;
                    popup_visuals.widgets.hovered = popup_inactive;
                    popup_visuals.widgets.active = popup_inactive;

                    for item in monitors {
                        let is_selected = item.id == monitor.id;
                        if ui.selectable_label(is_selected, &item.name).clicked() && !is_selected {
                            action = DisplaysAction::SelectMonitor(item.id.clone());
                        }
                    }
                });
        });

        ui.add_space(2.0);

        let mut val = monitor.brightness.value();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Brightness:")
                    .size(16.0)
                    .strong()
                    .color(palette.accent_text),
            );
            ui.add_space(6.0);
            if brightness_slider(ui, palette, &mut val) {
                action = DisplaysAction::SetBrightness(monitor.id.clone(), Brightness::new(val));
            }
        });

        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Level:")
                    .size(16.0)
                    .strong()
                    .color(palette.text_secondary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{val}%"))
                        .size(22.0)
                        .strong()
                        .monospace()
                        .color(palette.text_primary),
                );
            });
        });
    });

    action
}
