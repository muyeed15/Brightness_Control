//! Design tokens and theme application for Dark and Light modes.

use egui::epaint::Shadow;
use egui::{Color32, Context, CornerRadius, FontId, Margin, Stroke, Style, Visuals};

use crate::domain::settings::ThemeMode;

/// Brand warm amber/orange accent (`#FF8900`).
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(0xFF, 0x89, 0x00);
/// Subtle hover tint for brand accent.
pub const ACCENT_AMBER_HOVER: Color32 = Color32::from_rgb(0xFF, 0x9E, 0x2C);
/// Emerald green for "Up to date" status (`#279145`).
pub const STATUS_GREEN: Color32 = Color32::from_rgb(0x27, 0x91, 0x45);
/// Soft red for error / failed status.
pub const STATUS_RED: Color32 = Color32::from_rgb(0xD9, 0x4B, 0x4B);
/// Cool blue for informational badges.
pub const STATUS_BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);

/// Standard card corner radius (`10px`).
pub const CARD_RADIUS: u8 = 10;
/// Standard control/pill corner radius (`7px`).
pub const CONTROL_RADIUS: u8 = 7;
/// Standard inner card padding (`14px`).
pub const CARD_PADDING: i8 = 14;
/// Comfortable minimum height for primary and secondary action buttons.
pub const BUTTON_HEIGHT: f32 = 34.0;
/// Comfortable minimum height for compact/segmented buttons.
pub const COMPACT_BUTTON_HEIGHT: f32 = 32.0;

/// Resolved color palette for the active [`ThemeMode`].
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    /// Main window background.
    pub bg_window: Color32,
    /// Card and popup surface background.
    pub bg_card: Color32,
    /// Slightly elevated surface (buttons, dropdown triggers, chips).
    pub bg_elevated: Color32,
    /// Inactive slider track / toggle track / hover background.
    pub bg_track: Color32,
    /// Subtle `1px` border color.
    pub border_subtle: Color32,
    /// Primary heading and body text.
    pub text_primary: Color32,
    /// Secondary neutral text.
    pub text_secondary: Color32,
    /// Muted caption / hint text.
    pub text_muted: Color32,
    /// Brand accent fill color (`#FF8900`).
    pub accent: Color32,
    /// Accessible accent text color for light/dark surfaces.
    pub accent_text: Color32,
    /// Opaque subtle accent pill background.
    pub accent_bg: Color32,
    /// Success status text/icon color.
    pub success: Color32,
    /// Opaque subtle success pill background.
    pub success_bg: Color32,
    /// Error status text/icon color.
    pub danger: Color32,
    /// Opaque subtle danger pill background.
    pub danger_bg: Color32,
    /// Informational status color.
    pub info: Color32,
    /// Popup drop shadow.
    pub popup_shadow: Shadow,
}

impl ThemePalette {
    /// Returns the color palette for the given [`ThemeMode`].
    pub const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                bg_window: Color32::from_rgb(0x14, 0x14, 0x14),
                bg_card: Color32::from_rgb(0x1E, 0x1E, 0x1E),
                bg_elevated: Color32::from_rgb(0x26, 0x26, 0x26),
                bg_track: Color32::from_rgb(0x33, 0x33, 0x33),
                border_subtle: Color32::from_rgb(0x2E, 0x2E, 0x2E),
                text_primary: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                text_secondary: Color32::from_rgb(0xA3, 0xA3, 0xA3),
                text_muted: Color32::from_rgb(0x73, 0x73, 0x73),
                accent: ACCENT_AMBER,
                accent_text: ACCENT_AMBER,
                accent_bg: Color32::from_rgb(0x36, 0x25, 0x14),
                success: Color32::from_rgb(0x34, 0xB3, 0x57),
                success_bg: Color32::from_rgb(0x18, 0x2E, 0x1F),
                danger: STATUS_RED,
                danger_bg: Color32::from_rgb(0x36, 0x1D, 0x1D),
                info: STATUS_BLUE,
                popup_shadow: Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(110),
                },
            },
            ThemeMode::Light => Self {
                bg_window: Color32::from_rgb(0xF3, 0xF4, 0xF6),
                bg_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                bg_elevated: Color32::from_rgb(0xEB, 0xED, 0xF0),
                bg_track: Color32::from_rgb(0xD1, 0xD5, 0xDB),
                border_subtle: Color32::from_rgb(0xD5, 0xD9, 0xE0),
                text_primary: Color32::from_rgb(0x11, 0x18, 0x27),
                text_secondary: Color32::from_rgb(0x4B, 0x55, 0x63),
                text_muted: Color32::from_rgb(0x6B, 0x72, 0x80),
                accent: ACCENT_AMBER,
                accent_text: Color32::from_rgb(0xC2, 0x59, 0x00),
                accent_bg: Color32::from_rgb(0xFF, 0xF1, 0xE0),
                success: STATUS_GREEN,
                success_bg: Color32::from_rgb(0xE6, 0xF4, 0xEA),
                danger: Color32::from_rgb(0xC5, 0x30, 0x30),
                danger_bg: Color32::from_rgb(0xFD, 0xEC, 0xEC),
                info: Color32::from_rgb(0x25, 0x63, 0xEB),
                popup_shadow: Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_black_alpha(26),
                },
            },
        }
    }
}

/// Applies the visual theme and typography defaults to the `egui::Context`.
pub fn apply_theme(ctx: &Context, mode: ThemeMode) {
    let palette = ThemePalette::for_mode(mode);

    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    // Floating popups (ComboBox menus, tooltips) use `window_fill` and `window_stroke`;
    // `CentralPanel` explicitly paints `palette.bg_window`.
    visuals.window_fill = palette.bg_card;
    visuals.window_stroke = Stroke::new(1.0, palette.border_subtle);
    visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
    visuals.popup_shadow = palette.popup_shadow;
    visuals.panel_fill = palette.bg_window;
    visuals.faint_bg_color = palette.bg_elevated;
    visuals.extreme_bg_color = palette.bg_card;

    visuals.selection.bg_fill = palette.accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = palette.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = palette.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.inactive.bg_fill = palette.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = palette.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.hovered.bg_fill = palette.bg_track;
    visuals.widgets.hovered.weak_bg_fill = palette.bg_track;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.active.bg_fill = palette.accent;
    visuals.widgets.active.weak_bg_fill = palette.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.open.bg_fill = palette.bg_elevated;
    visuals.widgets.open.weak_bg_fill = palette.bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.border_subtle);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);

    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::proportional(17.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(13.5));

    let egui_theme = match mode {
        ThemeMode::Dark => egui::Theme::Dark,
        ThemeMode::Light => egui::Theme::Light,
    };
    ctx.set_style_of(egui_theme, style);
    ctx.set_theme(egui_theme);
}
