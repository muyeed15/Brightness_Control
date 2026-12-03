//! Monitor and brightness domain types.

use std::fmt;

/// Unique identifier for a display monitor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MonitorId(String);

impl MonitorId {
    /// Creates a new `MonitorId` from a string-like value.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the underlying identifier string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MonitorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Clamped display brightness percentage in the range `0..=100`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brightness(u8);

impl Brightness {
    /// Minimum allowed brightness percentage.
    #[cfg(any(target_os = "macos", test))]
    pub const MIN: u8 = 0;
    /// Maximum allowed brightness percentage.
    pub const MAX: u8 = 100;

    /// Creates a `Brightness` value clamped to `0..=100`.
    pub const fn new(value: u8) -> Self {
        if value > Self::MAX {
            Self(Self::MAX)
        } else {
            Self(value)
        }
    }

    /// Creates a `Brightness` value from a floating-point percentage, clamped and rounded.
    #[cfg(any(target_os = "macos", test))]
    pub fn from_f32(value: f32) -> Self {
        let clamped = value.clamp(f32::from(Self::MIN), f32::from(Self::MAX));
        Self(clamped.round() as u8)
    }

    /// Returns the integer brightness percentage (`0..=100`).
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl Default for Brightness {
    fn default() -> Self {
        Self(75)
    }
}

impl From<u8> for Brightness {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for Brightness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.0)
    }
}

/// Metadata and UI-relevant state for a single display monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Unique monitor identifier.
    pub id: MonitorId,
    /// Human-readable monitor model or display name.
    pub name: String,
    /// Whether this monitor is the primary OS display.
    pub is_primary: bool,
    /// Hardware brightness capability and current level when available.
    pub brightness: BrightnessControl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrightnessControl {
    Available(Brightness),
    Unavailable,
}

impl BrightnessControl {
    pub fn level(&self) -> Option<Brightness> {
        match self {
            Self::Available(level) => Some(*level),
            Self::Unavailable => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_clamps_above_max() {
        assert_eq!(Brightness::new(150).value(), 100);
        assert_eq!(Brightness::new(255).value(), 100);
        assert_eq!(Brightness::from(120).value(), 100);
    }

    #[test]
    fn brightness_preserves_valid_range() {
        assert_eq!(Brightness::new(0).value(), 0);
        assert_eq!(Brightness::new(42).value(), 42);
        assert_eq!(Brightness::new(100).value(), 100);
    }

    #[test]
    fn brightness_from_f32_clamps_and_rounds() {
        assert_eq!(Brightness::from_f32(-12.5).value(), 0);
        assert_eq!(Brightness::from_f32(49.6).value(), 50);
        assert_eq!(Brightness::from_f32(104.9).value(), 100);
    }

    #[test]
    fn brightness_display_formats_with_percent() {
        assert_eq!(Brightness::new(65).to_string(), "65%");
    }
}
