//! Application settings domain models.

/// Visual theme mode for the application UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    /// Modern dark system-utility theme (default).
    #[default]
    Dark,
    /// Clean light theme.
    Light,
}

impl ThemeMode {
    /// Returns the display label for the theme mode.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

/// User-configurable application preferences (in-memory UI state).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppSettings {
    /// Whether the app is configured to launch at OS startup.
    pub launch_at_startup: bool,
    /// Active UI color theme.
    pub theme: ThemeMode,
}
