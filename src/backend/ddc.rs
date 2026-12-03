//! Unified hardware backend for native backlights and DDC/CI monitors.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use ddc_hi::Ddc;
#[cfg(not(target_os = "linux"))]
use ddc_hi::Handle as DdcHandle;
#[cfg(target_os = "linux")]
use ddc_i2c::I2cDeviceDdc as DdcHandle;

use crate::backend::autostart::AutoStartManager;
use crate::backend::updater::UpdateChecker;
use crate::backend::{BackendError, BrightnessBackend, MonitorEvent};
use crate::domain::monitor::{Brightness, BrightnessControl, MonitorId, MonitorInfo};
use crate::domain::updater::{UpdateStatus, Version};

/// MCCS VCP feature code for Luminance / Brightness.
const VCP_LUMINANCE: u8 = 0x10;
/// Coalescing interval for hardware writes during a slider drag.
const WRITE_INTERVAL: Duration = Duration::from_millis(120);

pub(super) const PREFIX_BUILTIN: &str = "builtin:";
pub(crate) const PREFIX_MACOS_BUILTIN: &str = "macos-builtin:";
pub(crate) const PREFIX_DDC: &str = "ddc:";

struct BrightnessRequest {
    id: MonitorId,
    brightness: Brightness,
    request: u64,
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

/// Unified hardware [`BrightnessBackend`] with a background display worker.
pub struct DdcBackend {
    tx: Sender<BrightnessRequest>,
    events: Receiver<MonitorEvent>,
    next_request: u64,
    updater: UpdateChecker,
    autostart: AutoStartManager,
}

impl DdcBackend {
    /// Creates a new `DdcBackend` and spawns its background writer thread.
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        thread::spawn(move || {
            let mut hardware = Hardware::default();
            if event_tx.send(MonitorEvent::Scan(hardware.scan())).is_ok() {
                run_worker(rx, event_tx, hardware);
            }
        });
        Self {
            tx,
            events,
            next_request: 0,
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
    fn poll_monitor_event(&mut self) -> Result<Option<MonitorEvent>, BackendError> {
        match self.events.try_recv() {
            #[cfg(target_os = "macos")]
            Ok(MonitorEvent::Scan(Ok(mut monitors))) => {
                crate::backend::macos::name_external_monitors(&mut monitors);
                Ok(Some(MonitorEvent::Scan(Ok(monitors))))
            }
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(worker_stopped()),
        }
    }

    fn set_brightness(
        &mut self,
        id: &MonitorId,
        brightness: Brightness,
    ) -> Result<Option<u64>, BackendError> {
        let request = self.next_request;
        self.next_request = request.wrapping_add(1);
        self.tx
            .send(BrightnessRequest {
                id: id.clone(),
                brightness,
                request,
            })
            .map_err(|_| worker_stopped())?;
        Ok(Some(request))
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

fn worker_stopped() -> BackendError {
    BackendError::new("The display worker stopped. Restart the application to try again.")
}

#[cfg(target_os = "linux")]
use crate::backend::linux::{
    enumerate_ddc, enumerate_monitors as enumerate_system_monitors,
    write_brightness as write_builtin_brightness,
};

#[cfg(target_os = "macos")]
use crate::backend::macos::enumerate_monitors as enumerate_system_monitors;

#[cfg(windows)]
use crate::backend::windows::enumerate_monitors as enumerate_system_monitors;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn enumerate_system_monitors() -> Result<Vec<MonitorInfo>, BackendError> {
    Ok(Vec::new())
}

pub(super) struct DdcCandidate {
    pub(super) id: MonitorId,
    pub(super) name: Option<String>,
    pub(super) handle: DdcHandle,
}

#[cfg(target_os = "macos")]
fn enumerate_ddc() -> Result<Vec<DdcCandidate>, BackendError> {
    // ddc-hi uses the model description as DisplayInfo.id on macOS. The
    // underlying CGDirectDisplayID matches the CoreGraphics inventory instead.
    // Keep an unexpected transport panic separate from the system inventory.
    let monitors = std::panic::catch_unwind(ddc_macos::Monitor::enumerate)
        .map_err(|_| BackendError::new("DDC/CI discovery stopped unexpectedly."))?
        .map_err(|err| BackendError::new(format!("DDC/CI discovery failed: {err}")))?;
    Ok(monitors
        .into_iter()
        .map(|monitor| DdcCandidate {
            id: MonitorId::new(format!("{PREFIX_DDC}{}", monitor.handle().id)),
            name: None,
            handle: DdcHandle::MacOS(monitor),
        })
        .collect())
}

#[cfg(windows)]
use crate::backend::windows::enumerate_ddc;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn enumerate_ddc() -> Result<Vec<DdcCandidate>, BackendError> {
    Ok(ddc_hi::Display::enumerate()
        .into_iter()
        .map(|display| DdcCandidate {
            id: MonitorId::new(format!("{PREFIX_DDC}{}", display.info.id)),
            name: Some(display_name(&display.info)),
            handle: display.handle,
        })
        .collect())
}

struct DdcControl {
    handle: DdcHandle,
    max: u16,
}

impl DdcControl {
    fn probe(mut handle: DdcHandle) -> Result<(Self, Brightness), BackendError> {
        #[cfg(target_os = "macos")]
        let result = {
            let DdcHandle::MacOS(monitor) = &mut handle;
            crate::backend::macos::read_ddc_feature(monitor, VCP_LUMINANCE)
                .map_err(|error| error.to_string())
        };
        #[cfg(target_os = "linux")]
        let result = crate::backend::linux::read_ddc_feature(&mut handle, VCP_LUMINANCE);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let result = handle
            .get_vcp_feature(VCP_LUMINANCE)
            .map_err(|error| error.to_string());
        match result {
            Ok(vcp) => {
                let max = resolve_vcp_max(vcp.maximum());
                Ok((Self { handle, max }, vcp_to_brightness(vcp.value(), max)))
            }
            Err(error) => Err(BackendError::new(format!(
                "DDC/CI luminance probe failed: {error}"
            ))),
        }
    }

    fn write(&mut self, brightness: Brightness) -> Result<(), BackendError> {
        self.handle
            .set_vcp_feature(VCP_LUMINANCE, brightness_to_vcp(brightness, self.max))
            .map_err(|error| BackendError::new(format!("Could not set DDC/CI brightness: {error}")))
    }
}

#[derive(Default)]
struct Hardware {
    ddc: HashMap<MonitorId, DdcControl>,
    confirmed: HashMap<MonitorId, Brightness>,
}

impl Hardware {
    fn scan(&mut self) -> Result<Vec<MonitorInfo>, BackendError> {
        let mut monitors = enumerate_system_monitors()?;
        match enumerate_ddc() {
            Ok(displays) => {
                for DdcCandidate { id, name, handle } in displays {
                    #[cfg(windows)]
                    if !use_windows_ddc_fallback(&mut monitors, &id) {
                        continue;
                    }
                    let Some(info) = ddc_monitor(&mut monitors, &id) else {
                        continue;
                    };
                    if let Some(name) = name.filter(|name| !name.trim().is_empty())
                        && (!cfg!(any(windows, target_os = "linux")) || info.name.is_empty())
                    {
                        info.name = name;
                    }
                    self.record_ddc_probe(info, DdcControl::probe(handle));
                }
            }
            Err(error) => eprintln!("{error}"),
        }
        for monitor in &monitors {
            if matches!(parse_monitor_route(&monitor.id), MonitorRoute::Ddc(_))
                && !self.ddc.contains_key(&monitor.id)
            {
                eprintln!("No usable DDC/CI brightness control for '{}'.", monitor.id);
            }
        }
        self.confirmed = monitors
            .iter()
            .filter_map(|monitor| {
                monitor
                    .brightness
                    .level()
                    .map(|level| (monitor.id.clone(), level))
            })
            .collect();
        Ok(monitors)
    }

    fn record_ddc_probe(
        &mut self,
        monitor: &mut MonitorInfo,
        result: Result<(DdcControl, Brightness), BackendError>,
    ) {
        monitor.brightness = match result {
            Ok((control, level)) => {
                self.ddc.insert(monitor.id.clone(), control);
                BrightnessControl::Available(level)
            }
            Err(error) => {
                eprintln!("DDC/CI display '{}': {error}", monitor.id);
                BrightnessControl::Unavailable
            }
        };
    }

    fn write(&mut self, id: &MonitorId, brightness: Brightness) -> Result<(), BackendError> {
        if !self.confirmed.contains_key(id) {
            return Err(BackendError::new("Brightness control is unavailable."));
        }
        match parse_monitor_route(id) {
            MonitorRoute::BuiltIn(dev_name) => write_builtin_brightness(dev_name, brightness),
            MonitorRoute::MacOsBuiltIn(display_id) => {
                write_macos_builtin_brightness(display_id, brightness)
            }
            MonitorRoute::Ddc(_) => {
                let result = self.write_ddc(id, brightness);
                if result.is_err() {
                    self.confirmed.remove(id);
                }
                result
            }
            MonitorRoute::Unknown => Err(BackendError::new(format!("Unknown display '{id}'"))),
        }?;
        self.confirmed.insert(id.clone(), brightness);
        Ok(())
    }

    fn write_ddc(&mut self, id: &MonitorId, brightness: Brightness) -> Result<(), BackendError> {
        if let Some(control) = self.ddc.get_mut(id) {
            match control.write(brightness) {
                Ok(()) => return Ok(()),
                Err(error) => eprintln!("DDC/CI write retry for '{id}': {error}"),
            }
            self.ddc.remove(id);
            // Give the display time to process the Set VCP before probing again.
            thread::sleep(Duration::from_millis(50));
        }

        // Refresh a stale handle once after sleep or replug.
        let display = enumerate_ddc()?
            .into_iter()
            .find(|display| display.id == *id)
            .ok_or_else(|| BackendError::new("The DDC/CI connection was lost."))?;
        let (mut control, _) = DdcControl::probe(display.handle)?;
        control.write(brightness)?;
        self.ddc.insert(id.clone(), control);
        Ok(())
    }
}

/// Match macOS and Linux DDC handles to their OS display inventory.
fn ddc_monitor<'a>(
    monitors: &'a mut Vec<MonitorInfo>,
    id: &MonitorId,
) -> Option<&'a mut MonitorInfo> {
    if let Some(index) = monitors.iter().position(|monitor| monitor.id == *id) {
        return monitors.get_mut(index);
    }
    if cfg!(any(target_os = "linux", target_os = "macos")) {
        return None;
    }
    monitors.push(MonitorInfo {
        id: id.clone(),
        name: String::new(),
        is_primary: monitors.is_empty(),
        brightness: BrightnessControl::Unavailable,
    });
    monitors.last_mut()
}

#[cfg(any(windows, test))]
fn use_windows_ddc_fallback(monitors: &mut [MonitorInfo], ddc_id: &MonitorId) -> bool {
    let MonitorRoute::Ddc(path) = parse_monitor_route(ddc_id) else {
        return false;
    };
    let native_id = MonitorId::new(format!("{PREFIX_BUILTIN}{path}"));
    if let Some(monitor) = monitors.iter_mut().find(|monitor| monitor.id == native_id) {
        if monitor.brightness.level().is_some() {
            return false;
        }
        // Reuse this inventory entry for the VCP probe and route future writes
        // through its DDC handle if the probe succeeds.
        monitor.id = ddc_id.clone();
    }
    true
}

fn run_worker(
    rx: Receiver<BrightnessRequest>,
    events: Sender<MonitorEvent>,
    mut hardware: Hardware,
) {
    let mut pending = HashMap::new();
    let mut deadline: Option<Instant> = None;

    loop {
        let msg = if let Some(when) = deadline {
            let remaining = when.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                flush_pending(&mut hardware, &mut pending, &events);
                deadline = None;
                continue;
            }
            rx.recv_timeout(remaining)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };

        match msg {
            Ok(BrightnessRequest {
                id,
                brightness,
                request,
            }) => {
                pending.insert(id, (brightness, request));
                deadline.get_or_insert_with(|| Instant::now() + WRITE_INTERVAL);
            }
            Err(RecvTimeoutError::Timeout) => {
                flush_pending(&mut hardware, &mut pending, &events);
                deadline = None;
            }
            Err(RecvTimeoutError::Disconnected) => {
                flush_pending(&mut hardware, &mut pending, &events);
                break;
            }
        }
    }
}

fn flush_pending(
    hardware: &mut Hardware,
    pending: &mut HashMap<MonitorId, (Brightness, u64)>,
    events: &Sender<MonitorEvent>,
) {
    for (id, (brightness, request)) in pending.drain() {
        let result = hardware.write(&id, brightness);
        if let Err(error) = &result {
            eprintln!("Brightness write failed for '{id}': {error}");
        }
        let confirmed = hardware.confirmed.get(&id).copied();
        let _ = events.send(MonitorEvent::BrightnessWritten {
            id,
            request,
            confirmed,
            result,
        });
    }
}

#[cfg(windows)]
use crate::backend::windows::write_brightness as write_builtin_brightness;

#[cfg(not(any(target_os = "linux", windows)))]
fn write_builtin_brightness(_dev_name: &str, _brightness: Brightness) -> Result<(), BackendError> {
    Err(BackendError::new(
        "This built-in display backend is unavailable.",
    ))
}

#[cfg(target_os = "macos")]
use crate::backend::macos::write_builtin_brightness as write_macos_builtin_brightness;

#[cfg(not(target_os = "macos"))]
fn write_macos_builtin_brightness(
    _display_id: &str,
    _brightness: Brightness,
) -> Result<(), BackendError> {
    Err(BackendError::new(
        "The macOS display backend is unavailable.",
    ))
}

/// Ensures a reported VCP `maximum` of `0` falls back to `100` so buggy monitor
/// firmware never locks brightness writes to zero.
pub(crate) const fn resolve_vcp_max(reported_max: u16) -> u16 {
    if reported_max == 0 { 100 } else { reported_max }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn display_name(info: &ddc_hi::DisplayInfo) -> String {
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

    #[test]
    fn windows_ddc_reuses_only_the_matching_unavailable_device() {
        let mut monitors = [
            ("panel-a", BrightnessControl::Available(Brightness::new(70))),
            ("panel-b", BrightnessControl::Unavailable),
        ]
        .map(|(path, brightness)| MonitorInfo {
            id: MonitorId::new(format!("{PREFIX_BUILTIN}{path}")),
            name: "Same Monitor Model".to_owned(),
            is_primary: path == "panel-a",
            brightness,
        })
        .to_vec();

        assert!(!use_windows_ddc_fallback(
            &mut monitors,
            &MonitorId::new("ddc:panel-a")
        ));
        let fallback = MonitorId::new("ddc:panel-b");
        assert!(use_windows_ddc_fallback(&mut monitors, &fallback));
        let entry = ddc_monitor(&mut monitors, &fallback).unwrap();
        assert_eq!(entry.brightness, BrightnessControl::Unavailable);
        assert_eq!(monitors.len(), 2);
        assert_eq!(monitors[0].id, MonitorId::new("builtin:panel-a"));
        assert_eq!(monitors[1].id, fallback);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_ddc_matches_display_id_even_when_model_names_are_identical() {
        let mut monitors = [21, 42]
            .map(|id| MonitorInfo {
                id: MonitorId::new(format!("{PREFIX_DDC}{id}")),
                name: "Same Monitor Model".to_owned(),
                is_primary: false,
                brightness: BrightnessControl::Unavailable,
            })
            .to_vec();

        let id = MonitorId::new("ddc:42");
        let matched = ddc_monitor(&mut monitors, &id).unwrap();
        matched.brightness = BrightnessControl::Available(Brightness::new(60));

        assert!(ddc_monitor(&mut monitors, &MonitorId::new("ddc:99")).is_none());
        assert_eq!(monitors.len(), 2);
        assert!(matches!(
            monitors[0].brightness,
            BrightnessControl::Unavailable
        ));
        assert_eq!(
            monitors[1].brightness,
            BrightnessControl::Available(Brightness::new(60))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn checksum_failure_keeps_the_external_and_builtin_displays_in_the_inventory() {
        let external_id = MonitorId::new("ddc:42");
        let builtin_brightness = BrightnessControl::Available(Brightness::new(70));
        let mut monitors = vec![
            MonitorInfo {
                id: MonitorId::new("macos-builtin:1"),
                name: "Built-in Retina Display".to_owned(),
                is_primary: true,
                brightness: builtin_brightness.clone(),
            },
            MonitorInfo {
                id: external_id.clone(),
                name: "External Display".to_owned(),
                is_primary: false,
                brightness: BrightnessControl::Unavailable,
            },
        ];
        let mut hardware = Hardware::default();
        let checksum_error = "DDC/CI checksum mismatch";
        hardware.record_ddc_probe(
            ddc_monitor(&mut monitors, &external_id).unwrap(),
            Err(BackendError::new(checksum_error)),
        );

        assert_eq!(monitors.len(), 2);
        assert_eq!(monitors[0].brightness, builtin_brightness);
        assert_eq!(monitors[1].id, external_id);
        assert_eq!(monitors[1].brightness, BrightnessControl::Unavailable);
        assert!(!hardware.ddc.contains_key(&external_id));
    }

    #[test]
    fn worker_coalesces_requests_and_reports_unavailable_brightness() {
        let (tx, rx) = mpsc::channel();
        let (events, results) = mpsc::channel();
        let id = MonitorId::new("ddc:missing");
        for (request, level) in [(0, 30), (1, 60)] {
            tx.send(BrightnessRequest {
                id: id.clone(),
                brightness: Brightness::new(level),
                request,
            })
            .unwrap();
        }
        drop(tx);

        run_worker(rx, events, Hardware::default());

        assert!(matches!(
            results.recv().unwrap(),
            MonitorEvent::BrightnessWritten {
                id: failed_id,
                request: 1,
                confirmed: None,
                result: Err(_),
            } if failed_id == id
        ));
        assert!(matches!(
            results.try_recv(),
            Err(TryRecvError::Disconnected)
        ));
    }
}
