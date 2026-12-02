//! Bottom footer bar with version/update status and Settings / Check Update actions.

use egui::{Align, Layout, RichText, Ui};

use crate::domain::updater::{UpdateStatus, Version};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::action_button;

/// User actions emitted by the bottom footer bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterAction {
    /// No action taken this frame.
    None,
    /// Open the Settings sub-view.
    OpenSettings,
    /// Open the Updates sub-view / check for updates.
    OpenUpdates,
}

/// Computes the footer status label and whether an update is highlighted.
pub(crate) fn footer_status_text(
    version: &Version,
    update_status: &UpdateStatus,
) -> (String, bool) {
    match update_status {
        UpdateStatus::Available { .. } => ("Updates are available!".to_owned(), true),
        UpdateStatus::Idle
        | UpdateStatus::Checking
        | UpdateStatus::UpToDate
        | UpdateStatus::Failed(_) => (format!("Version: {version}"), false),
    }
}

/// Renders the bottom footer row and returns any [`FooterAction`] triggered.
pub fn show(
    ui: &mut Ui,
    palette: &ThemePalette,
    version: &Version,
    update_status: &UpdateStatus,
) -> FooterAction {
    let mut action = FooterAction::None;

    ui.horizontal(|ui| {
        let (status_text, is_available) = footer_status_text(version, update_status);
        let status_color = if is_available {
            palette.danger
        } else {
            palette.text_muted
        };

        ui.label(RichText::new(status_text).size(12.5).color(status_color));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action_button(ui, palette, "Check Update", false).clicked() {
                action = FooterAction::OpenUpdates;
            }
            if action_button(ui, palette, "Settings", false).clicked() {
                action = FooterAction::OpenSettings;
            }
        });
    });

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_shows_updates_available_only_for_available_status() {
        let current = Version::new(2, 0, 0, None);

        assert_eq!(
            footer_status_text(
                &current,
                &UpdateStatus::Available {
                    latest: Version::new(2, 1, 0, None),
                }
            ),
            ("Updates are available!".to_owned(), true)
        );
    }

    #[test]
    fn footer_shows_version_for_all_non_available_states() {
        let current = Version::new(2, 0, 0, None);
        let expected = ("Version: 2.0.0".to_owned(), false);

        assert_eq!(footer_status_text(&current, &UpdateStatus::Idle), expected);
        assert_eq!(
            footer_status_text(&current, &UpdateStatus::Checking),
            expected
        );
        assert_eq!(
            footer_status_text(&current, &UpdateStatus::UpToDate),
            expected
        );
        assert_eq!(
            footer_status_text(&current, &UpdateStatus::Failed("offline".to_owned())),
            expected
        );
    }
}
