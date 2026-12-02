//! Reusable, self-contained custom UI widgets.

use egui::{
    Color32, CornerRadius, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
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

/// Renders an iOS/modern-style pill toggle switch accented with `#FF8900`.
pub fn toggle_switch(ui: &mut Ui, palette: &ThemePalette, on: &mut bool) -> Response {
    let desired_size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let track_color = if *on {
            if response.hovered() {
                ACCENT_AMBER_HOVER
            } else {
                palette.accent
            }
        } else {
            palette.bg_track
        };

        let radius = rect.height() * 0.5;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius as u8), track_color);
        if !*on {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(radius as u8),
                Stroke::new(1.0, palette.border_subtle),
                egui::StrokeKind::Inside,
            );
        }

        let circle_radius = radius - 3.0;
        let min_x = rect.left() + radius;
        let max_x = rect.right() - radius;
        let center_x = egui::lerp(min_x..=max_x, how_on);
        let center = Pos2::new(center_x, rect.center().y);

        ui.painter()
            .circle_filled(center, circle_radius, Color32::WHITE);
    }

    response
}

/// Renders a custom `0–100` brightness slider accented with `#FF8900`.
///
/// Returns `true` if the user changed `value`.
pub fn brightness_slider(ui: &mut Ui, palette: &ThemePalette, value: &mut u8) -> bool {
    let mut changed = false;
    let slider_width = ui.available_width().max(80.0);
    let desired_size = Vec2::new(slider_width, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click_and_drag());

    if (response.dragged() || response.clicked())
        && let Some(pointer_pos) = response.interact_pointer_pos()
    {
        let usable_left = rect.left() + 8.0;
        let usable_right = rect.right() - 8.0;
        let t = ((pointer_pos.x - usable_left) / (usable_right - usable_left)).clamp(0.0, 1.0);
        let new_val = (t * 100.0).round() as u8;
        if new_val != *value {
            *value = new_val;
            changed = true;
        }
    }

    if ui.is_rect_visible(rect) {
        let t = f32::from(*value) / 100.0;
        let track_height = 6.0;
        let track_rect =
            Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 16.0, track_height));

        ui.painter()
            .rect_filled(track_rect, CornerRadius::same(3), palette.bg_track);

        let active_width = track_rect.width() * t;
        let active_rect = Rect::from_min_size(
            track_rect.min,
            Vec2::new(active_width.max(0.0), track_height),
        );
        ui.painter()
            .rect_filled(active_rect, CornerRadius::same(3), palette.accent);

        let knob_x = track_rect.left() + active_width;
        let knob_center = Pos2::new(knob_x, rect.center().y);
        let knob_radius = if response.hovered() || response.dragged() {
            8.5
        } else {
            7.5
        };

        ui.painter()
            .circle_filled(knob_center, knob_radius, Color32::WHITE);
        ui.painter()
            .circle_stroke(knob_center, knob_radius, Stroke::new(2.0, palette.accent));
    }

    changed
}
