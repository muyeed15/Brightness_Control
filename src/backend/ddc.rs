//! Unified hardware backend supporting built-in displays (`brightness` on
//! Linux/Windows) and external DDC/CI monitors (`ddc-hi`).

use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ddc_hi::{Ddc, Display};

use crate::backend::autostart::AutoStartManager;
use crate::backend::updater::UpdateChecker;
use crate::backend::{BackendError, BrightnessBackend};
use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};
use crate::domain::updater::{UpdateStatus, Version};

/// MCCS VCP feature code for Luminance / Brightness.
const VCP_LUMINANCE: u8 = 0x10;
/// Debounce window for coalescing rapid slider drags before hardware writes.
const DEBOUNCE_DURATION: Duration = Duration::from_millis(120);

const PREFIX_BUILTIN: &str = "builtin:";
const PREFIX_MACOS_BUILTIN: &str = "macos-builtin:";
const PREFIX_DDC: &str = "ddc:";

enum WorkerMsg {
    Set {
        id: MonitorId,
        brightness: Brightness,
    },
}

/// Target driver route parsed from a [`MonitorId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MonitorRoute<'a> {
    BuiltIn(&'a str),
    MacOsBuiltIn(&'a str),
    Ddc(&'a str),
    Unknown,
}

/// Parses a [`MonitorId`] into its hardware driver route.
pub(crate) fn parse_monitor_route(id: &MonitorId) -> MonitorRoute<'_> {
    let raw = id.as_str();
    if let Some(dev) = raw.strip_prefix(PREFIX_BUILTIN) {
        MonitorRoute::BuiltIn(dev)
    } else if let Some(display_id) = raw.strip_prefix(PREFIX_MACOS_BUILTIN) {
        MonitorRoute::MacOsBuiltIn(display_id)
    } else if let Some(ddc_id) = raw.strip_prefix(PREFIX_DDC) {
        MonitorRoute::Ddc(ddc_id)
    } else {
        MonitorRoute::Unknown
    }
}

/// Unified hardware [`BrightnessBackend`] with a non-blocking debounced worker thread.
pub struct DdcBackend {
    tx: Sender<WorkerMsg>,
    updater: UpdateChecker,
    autostart: AutoStartManager,
}

impl DdcBackend {
    /// Creates a new `DdcBackend` and spawns its background writer thread.
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || run_worker(rx));
        Self {
            tx,
            updater: UpdateChecker::new(),
            autostart: AutoStartManager::new(),
        }
    }
}

impl Default for DdcBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl BrightnessBackend for DdcBackend {
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>, BackendError> {
        let mut monitors = enumerate_builtin_monitors();
        let has_primary = monitors.iter().any(|m| m.is_primary);

        for mut display in Display::enumerate() {
            let Ok(vcp) = display.handle.get_vcp_feature(VCP_LUMINANCE) else {
                continue;
            };

            let brightness = vcp_to_brightness(vcp.value(), vcp.maximum());
            let name = display_name(&display.info);
            let is_primary = !has_primary && monitors.is_empty();

            monitors.push(MonitorInfo {
                id: MonitorId::new(format!("{PREFIX_DDC}{}", display.info.id)),
                name,
                is_primary,
                brightness,
            });
        }

        Ok(monitors)
    }

    fn set_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Result<(), BackendError> {
        self.tx
            .send(WorkerMsg::Set {
                id: id.clone(),
                brightness,
            })
            .map_err(|_| {
                BackendError::new("Hardware brightness worker thread is no longer running")
            })
    }

    fn check_updates(&mut self, current: &Version) -> UpdateStatus {
        self.updater.start_check(current.clone())
    }

    fn poll_update_status(&mut self) -> Option<UpdateStatus> {
        self.updater.try_recv()
    }

    fn is_launch_at_startup_enabled(&self) -> bool {
        self.autostart.is_enabled()
    }

    fn set_launch_at_startup(&mut self, enabled: bool) -> Result<(), BackendError> {
        self.autostart.set_enabled(enabled)
    }
}

#[cfg(any(target_os = "linux", windows))]
fn enumerate_builtin_monitors() -> Vec<MonitorInfo> {
    use brightness::blocking::Brightness as _;

    let mut monitors = Vec::new();
    for device_res in brightness::blocking::brightness_devices() {
        let Ok(device) = device_res else {
            continue;
        };
        let Ok(dev_name) = device.device_name() else {
            continue;
        };
        let friendly = device
            .friendly_device_name()
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Built-in Display".to_owned());
        let pct = device.get().unwrap_or(75).min(100) as u8;
        let is_primary = monitors.is_empty();

        monitors.push(MonitorInfo {
            id: MonitorId::new(format!("{PREFIX_BUILTIN}{dev_name}")),
            name: friendly,
            is_primary,
            brightness: Brightness::new(pct),
        });
    }
    monitors
}

#[cfg(target_os = "macos")]
fn enumerate_builtin_monitors() -> Vec<MonitorInfo> {
    crate::backend::macos::enumerate_builtin_monitors()
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn enumerate_builtin_monitors() -> Vec<MonitorInfo> {
    Vec::new()
}

fn run_worker(rx: mpsc::Receiver<WorkerMsg>) {
    let mut displays: Vec<Display> = Vec::new();
    let mut max_values: HashMap<String, u16> = HashMap::new();
    let mut pending: HashMap<MonitorId, Brightness> = HashMap::new();
    let mut last_event: Option<Instant> = None;

    loop {
        let msg = if let Some(since) = last_event {
            let elapsed = since.elapsed();
            if elapsed >= DEBOUNCE_DURATION {
                flush_pending(&mut displays, &mut max_values, &mut pending);
                last_event = None;
                continue;
            }
            match rx.recv_timeout(DEBOUNCE_DURATION - elapsed) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => {
                    flush_pending(&mut displays, &mut max_values, &mut pending);
                    last_event = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    flush_pending(&mut displays, &mut max_values, &mut pending);
                    break;
                }
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break,
            }
        };

        if let Some(WorkerMsg::Set { id, brightness }) = msg {
            pending.insert(id, brightness);
            last_event = Some(Instant::now());
        }
    }
}

fn flush_pending(
    displays: &mut Vec<Display>,
    max_values: &mut HashMap<String, u16>,
    pending: &mut HashMap<MonitorId, Brightness>,
) {
    if pending.is_empty() {
        return;
    }

    for (id, brightness) in pending.drain() {
        match parse_monitor_route(&id) {
            MonitorRoute::BuiltIn(dev_name) => {
                write_builtin_brightness(dev_name, brightness);
            }
            MonitorRoute::MacOsBuiltIn(display_id) => {
                write_macos_builtin_brightness(display_id, brightness);
            }
            MonitorRoute::Ddc(ddc_id) => {
                write_ddc_brightness(displays, max_values, ddc_id, brightness);
            }
            MonitorRoute::Unknown => {
                eprintln!("Unknown monitor route for '{id}'");
            }
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
fn write_builtin_brightness(dev_name: &str, brightness: Brightness) {
    use brightness::blocking::Brightness as _;

    for device_res in brightness::blocking::brightness_devices() {
        let Ok(device) = device_res else {
            continue;
        };
        if device.device_name().ok().as_deref() == Some(dev_name) {
            if let Err(err) = device.set(u32::from(brightness.value())) {
                eprintln!("Built-in set_brightness failed for '{dev_name}': {err}");
            }
            return;
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn write_builtin_brightness(_dev_name: &str, _brightness: Brightness) {}

#[cfg(target_os = "macos")]
fn write_macos_builtin_brightness(display_id: &str, brightness: Brightness) {
    crate::backend::macos::write_builtin_brightness(display_id, brightness);
}

#[cfg(not(target_os = "macos"))]
fn write_macos_builtin_brightness(_display_id: &str, _brightness: Brightness) {}

fn write_ddc_brightness(
    displays: &mut Vec<Display>,
    max_values: &mut HashMap<String, u16>,
    ddc_id: &str,
    brightness: Brightness,
) {
    if displays.is_empty() || !displays.iter().any(|d| d.info.id == ddc_id) {
        *displays = Display::enumerate();
        max_values.remove(ddc_id);
    }

    let Some(display) = displays.iter_mut().find(|d| d.info.id == ddc_id) else {
        return;
    };

    let max = *max_values.entry(ddc_id.to_owned()).or_insert_with(|| {
        let raw_max = display
            .handle
            .get_vcp_feature(VCP_LUMINANCE)
            .map(|v| v.maximum())
            .unwrap_or(100);
        resolve_vcp_max(raw_max)
    });

    let scaled = brightness_to_vcp(brightness, max);
    if let Err(err) = display.handle.set_vcp_feature(VCP_LUMINANCE, scaled) {
        // Handle may have gone stale after monitor sleep/replug; re-enumerate and retry once.
        *displays = Display::enumerate();
        max_values.remove(ddc_id);
        if let Some(refreshed) = displays.iter_mut().find(|d| d.info.id == ddc_id) {
            let retry_max = *max_values.entry(ddc_id.to_owned()).or_insert_with(|| {
                let raw_max = refreshed
                    .handle
                    .get_vcp_feature(VCP_LUMINANCE)
                    .map(|v| v.maximum())
                    .unwrap_or(100);
                resolve_vcp_max(raw_max)
            });
            let retry_scaled = brightness_to_vcp(brightness, retry_max);
            if let Err(retry_err) = refreshed
                .handle
                .set_vcp_feature(VCP_LUMINANCE, retry_scaled)
            {
                eprintln!("DDC/CI set_brightness failed for '{ddc_id}': {retry_err}");
            }
        } else {
            eprintln!("DDC/CI set_brightness failed for '{ddc_id}': {err}");
        }
    }
}

/// Ensures a reported VCP `maximum` of `0` falls back to `100` so buggy monitor
/// firmware never locks brightness writes to zero.
pub(crate) const fn resolve_vcp_max(reported_max: u16) -> u16 {
    if reported_max == 0 { 100 } else { reported_max }
}

fn display_name(info: &ddc_hi::DisplayInfo) -> String {
    if let Some(model) = info.model_name.as_deref().filter(|s| !s.trim().is_empty()) {
        return model.trim().to_owned();
    }
    match (&info.manufacturer_id, info.model_id) {
        (Some(mfg), Some(model_id)) => format!("{mfg} {model_id}"),
        (Some(mfg), None) => mfg.clone(),
        _ => info.id.clone(),
    }
}

/// Normalizes a raw DDC/CI VCP `(current, max)` pair into a clamped `0..=100` [`Brightness`].
pub(crate) fn vcp_to_brightness(current: u16, max: u16) -> Brightness {
    if max == 0 {
        return Brightness::new(0);
    }
    let ratio = f64::from(current.min(max)) / f64::from(max);
    Brightness::new((ratio * 100.0).round() as u8)
}

/// Scales a `0..=100` [`Brightness`] into a raw DDC/CI VCP value in `0..=max`.
pub(crate) fn brightness_to_vcp(brightness: Brightness, max: u16) -> u16 {
    if max == 0 {
        return 0;
    }
    let ratio = f64::from(brightness.value()) / 100.0;
    (ratio * f64::from(max)).round().clamp(0.0, f64::from(max)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vcp_to_brightness_handles_standard_100_max() {
        assert_eq!(vcp_to_brightness(0, 100).value(), 0);
        assert_eq!(vcp_to_brightness(75, 100).value(), 75);
        assert_eq!(vcp_to_brightness(100, 100).value(), 100);
    }

    #[test]
    fn vcp_to_brightness_normalizes_non_100_max_and_zero_max() {
        assert_eq!(vcp_to_brightness(128, 255).value(), 50);
        assert_eq!(vcp_to_brightness(255, 255).value(), 100);
        assert_eq!(vcp_to_brightness(300, 255).value(), 100);
        assert_eq!(vcp_to_brightness(50, 0).value(), 0);
    }

    #[test]
    fn brightness_to_vcp_scales_to_monitor_max() {
        assert_eq!(brightness_to_vcp(Brightness::new(0), 255), 0);
        assert_eq!(brightness_to_vcp(Brightness::new(50), 255), 128);
        assert_eq!(brightness_to_vcp(Brightness::new(100), 255), 255);
        assert_eq!(brightness_to_vcp(Brightness::new(75), 100), 75);
        assert_eq!(brightness_to_vcp(Brightness::new(50), 0), 0);
    }

    #[test]
    fn parse_monitor_route_routes_builtin_ddc_and_unknown() {
        assert_eq!(
            parse_monitor_route(&MonitorId::new("builtin:intel_backlight")),
            MonitorRoute::BuiltIn("intel_backlight")
        );
        assert_eq!(
            parse_monitor_route(&MonitorId::new("macos-builtin:1")),
            MonitorRoute::MacOsBuiltIn("1")
        );
        assert_eq!(
            parse_monitor_route(&MonitorId::new("ddc:DISPLAY1")),
            MonitorRoute::Ddc("DISPLAY1")
        );
        assert_eq!(
            parse_monitor_route(&MonitorId::new("other")),
            MonitorRoute::Unknown
        );
    }

    #[test]
    fn resolve_vcp_max_guards_zero_max() {
        assert_eq!(resolve_vcp_max(0), 100);
        assert_eq!(resolve_vcp_max(100), 100);
        assert_eq!(resolve_vcp_max(255), 255);
    }
}
