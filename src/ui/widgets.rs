//! Reusable, self-contained custom UI widgets.

use egui::{
    Color32, CornerRadius, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

use crate::ui::theme::{
    ACCENT_AMBER_HOVER, BUTTON_HEIGHT, CARD_PADDING, CARD_RADIUS, CONTROL_RADIUS, ThemePalette,
};

/// Renders a rounded card container with a subtle `1px` border and generous padding.
pub fn card(ui: &mut Ui, palette: &ThemePalette, add_contents: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border_subtle))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::same(CARD_PADDING))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            add_contents(ui);
        });
}

/// Renders a comfortable, consistently sized action button.
pub fn action_button(ui: &mut Ui, palette: &ThemePalette, label: &str, primary: bool) -> Response {
    let (fill, border, text_color) = if primary {
        (palette.accent, Stroke::NONE, Color32::WHITE)
    } else {
        (
            palette.bg_elevated,
            Stroke::new(1.0, palette.border_subtle),
            palette.text_primary,
        )
    };

    let button = egui::Button::new(RichText::new(label).size(13.0).strong().color(text_color))
        .fill(fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(0.0, BUTTON_HEIGHT));

    ui.add(button)
}

/// Renders a compact rounded pill badge.
pub fn status_badge(ui: &mut Ui, text: &str, bg_color: Color32, text_color: Color32) {
    Frame::NONE
        .fill(bg_color)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(text_color));
        });
}

/// Draws the original pill switch with egui's click and keyboard handling.
pub fn toggle_switch(ui: &mut Ui, palette: &ThemePalette, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, ""));

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let track_color = match (*on, response.hovered()) {
            (true, true) => ACCENT_AMBER_HOVER,
            (true, false) => palette.accent,
            (false, _) => palette.bg_track,
        };
        let radius = rect.height() * 0.5;
        let rounding = CornerRadius::same(radius as u8);
        let painter = ui.painter();
        painter.rect_filled(rect, rounding, track_color);
        if !*on {
            painter.rect_stroke(
                rect,
                rounding,
                Stroke::new(1.0, palette.border_subtle),
                StrokeKind::Inside,
            );
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(rounding.nw + 2),
                Stroke::new(1.0, palette.accent_text),
                StrokeKind::Inside,
            );
        }

        let center_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        painter.circle_filled(
            Pos2::new(center_x, rect.center().y),
            radius - 3.0,
            Color32::WHITE,
        );
    }
    response
}

/// Uses egui's slider input and accessibility with the original track and knob.
pub fn brightness_slider(ui: &mut Ui, palette: &ThemePalette, value: &mut u8) -> Response {
    const HEIGHT: f32 = 24.0;
    const TRACK_INSET: f32 = 8.0;

    let width = ui.available_width().max(80.0);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = width;
            ui.spacing_mut().interact_size.y = HEIGHT;
            ui.set_opacity(0.0);
            ui.add(
                egui::Slider::new(value, 0..=100)
                    .show_value(false)
                    .step_by(1.0)
                    .smart_aim(false)
                    // Match the native input's handle travel to the painted track.
                    .handle_shape(egui::style::HandleShape::Rect {
                        aspect_ratio: TRACK_INSET / (HEIGHT / 2.5),
                    }),
            )
        })
        .inner;

    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        let track = Rect::from_center_size(
            rect.center(),
            Vec2::new(rect.width() - 2.0 * TRACK_INSET, 6.0),
        );
        let active_width = track.width() * f32::from(*value) / 100.0;
        let active = Rect::from_min_size(track.min, Vec2::new(active_width, track.height()));
        let painter = ui.painter();
        painter.rect_filled(track, CornerRadius::same(3), palette.bg_track);
        painter.rect_filled(active, CornerRadius::same(3), palette.accent);

        let center = Pos2::new(active.right(), rect.center().y);
        let radius = if response.hovered() || response.dragged() {
            8.5
        } else {
            7.5
        };
        painter.circle_filled(center, radius, Color32::WHITE);
        painter.circle_stroke(center, radius, Stroke::new(2.0, palette.accent));
        if response.has_focus() {
            painter.circle_stroke(center, radius + 3.0, Stroke::new(1.0, palette.accent_text));
        }
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::ThemeMode;

    fn key_press(key: egui::Key) -> egui::RawInput {
        egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn brightness_slider_can_be_adjusted_with_the_keyboard() {
        let context = egui::Context::default();
        let palette = ThemePalette::for_mode(ThemeMode::Dark);
        let mut value = 50;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                brightness_slider(ui, &palette, &mut value).request_focus();
            })
            .textures_delta
            .clear();

        context
            .run_ui(key_press(egui::Key::ArrowRight), |ui| {
                assert!(brightness_slider(ui, &palette, &mut value).changed());
            })
            .textures_delta
            .clear();
        assert_eq!(value, 51);
    }

    #[test]
    fn clicking_the_painted_track_moves_the_brightness_slider() {
        let context = egui::Context::default();
        let palette = ThemePalette::for_mode(ThemeMode::Dark);
        let mut value = 20;
        let mut target = Pos2::ZERO;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                let rect = brightness_slider(ui, &palette, &mut value).rect;
                target = Pos2::new(
                    egui::lerp((rect.left() + 8.0)..=(rect.right() - 8.0), 0.75),
                    rect.center().y,
                );
            })
            .textures_delta
            .clear();

        let input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        context
            .run_ui(input, |ui| {
                assert!(brightness_slider(ui, &palette, &mut value).changed());
            })
            .textures_delta
            .clear();
        assert_eq!(value, 75);
    }

    #[test]
    fn startup_switch_can_be_toggled_with_the_keyboard() {
        let context = egui::Context::default();
        let palette = ThemePalette::for_mode(ThemeMode::Dark);
        let mut enabled = false;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                toggle_switch(ui, &palette, &mut enabled).request_focus();
            })
            .textures_delta
            .clear();

        context
            .run_ui(key_press(egui::Key::Space), |ui| {
                assert!(toggle_switch(ui, &palette, &mut enabled).changed());
            })
            .textures_delta
            .clear();
        assert!(enabled);
    }
}
