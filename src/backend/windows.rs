//! Windows display inventory and fallback to the stock DXVA2 DDC/CI API.

use std::{collections::HashSet, io, mem::size_of};

use brightness::blocking::{Brightness as _, brightness_devices};
use ddc_hi::Handle;
use windows_sys::Win32::{
    Graphics::Gdi::{
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, HMONITOR,
        MONITORINFOEXW,
    },
    UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY},
};

use crate::backend::{
    BackendError,
    ddc::{DdcCandidate, PREFIX_BUILTIN, PREFIX_DDC},
};
use crate::domain::monitor::{Brightness, BrightnessControl, MonitorId, MonitorInfo};

struct DisplaySource {
    handle: HMONITOR,
    is_primary: bool,
    devices: Vec<DISPLAY_DEVICEW>,
}

pub(super) fn enumerate_monitors() -> Result<Vec<MonitorInfo>, BackendError> {
    use brightness::blocking::windows::BrightnessExt as _;

    let mut monitors = Vec::new();
    let mut seen = HashSet::new();
    for device in brightness_devices() {
        let device = match device {
            Ok(device) => device,
            Err(error) => {
                eprintln!("Windows brightness device discovery: {error:#?}");
                continue;
            }
        };
        let Ok(path) = device.device_path() else {
            continue;
        };
        if path.is_empty() || !seen.insert(path.to_ascii_lowercase()) {
            continue;
        }
        let name = device
            .friendly_device_name()
            .ok()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| device.device_description().ok())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Windows Display".to_owned());
        let brightness = match device.get() {
            Ok(value) => BrightnessControl::Available(Brightness::new(value.min(100) as u8)),
            Err(error) => {
                eprintln!("Windows brightness read failed for '{name}': {error:#?}");
                BrightnessControl::Unavailable
            }
        };
        monitors.push(MonitorInfo {
            id: monitor_id(PREFIX_BUILTIN, &path),
            name,
            is_primary: false,
            brightness,
        });
    }

    // Windows can report a display even when neither brightness API can
    // open it. Keep those displays in the inventory as unsupported.
    match display_sources() {
        Ok(sources) => {
            for source in sources {
                for device in source.devices {
                    let path = wide_string(&device.DeviceID);
                    if path.is_empty() {
                        continue;
                    }
                    let id = monitor_id(PREFIX_BUILTIN, &path);
                    if let Some(monitor) = monitors.iter_mut().find(|monitor| monitor.id == id) {
                        monitor.is_primary = source.is_primary;
                    } else {
                        let description = wide_string(&device.DeviceString);
                        monitors.push(MonitorInfo {
                            id,
                            name: if description.trim().is_empty() {
                                "Windows Display".to_owned()
                            } else {
                                description
                            },
                            is_primary: source.is_primary,
                            brightness: BrightnessControl::Unavailable,
                        });
                    }
                }
            }
        }
        Err(error) if monitors.is_empty() => return Err(error),
        Err(error) => eprintln!("{error}"),
    }
    Ok(monitors)
}

pub(super) fn enumerate_ddc() -> Result<Vec<DdcCandidate>, BackendError> {
    let mut candidates = Vec::new();
    for source in display_sources()? {
        // In mirrored mode a logical monitor can have several physical
        // targets. Only use the fallback when the device path is unambiguous.
        let [device] = source.devices.as_slice() else {
            continue;
        };
        let path = wide_string(&device.DeviceID);
        if path.is_empty() {
            continue;
        }

        let physical = match ddc_winapi::get_physical_monitors_from_hmonitor(source.handle.cast()) {
            Ok(physical) => physical,
            Err(error) => {
                eprintln!("Windows DDC/CI monitor handle discovery failed: {error}");
                continue;
            }
        };
        let mut physical: Vec<_> = physical
            .into_iter()
            // SAFETY: DXVA2 returned owned handles; Monitor releases them on drop.
            .map(|handle| unsafe { ddc_winapi::Monitor::new(handle) })
            .collect();
        if physical.len() == 1 {
            let handle = physical.remove(0);
            candidates.push(DdcCandidate {
                id: monitor_id(PREFIX_DDC, &path),
                name: Some(handle.description()),
                handle: Handle::WinApi(handle),
            });
        }
    }
    Ok(candidates)
}

pub(super) fn write_brightness(path: &str, brightness: Brightness) -> Result<(), BackendError> {
    use brightness::blocking::windows::BrightnessExt as _;

    for device in brightness_devices().flatten() {
        if device
            .device_path()
            .is_ok_and(|candidate| candidate.eq_ignore_ascii_case(path))
        {
            return device.set(u32::from(brightness.value())).map_err(|error| {
                BackendError::new(format!("Windows brightness write failed: {error:#?}"))
            });
        }
    }
    Err(BackendError::new(
        "The Windows display is no longer available.",
    ))
}

fn display_sources() -> Result<Vec<DisplaySource>, BackendError> {
    let handles = ddc_winapi::enumerate_monitors()
        .map_err(|error| BackendError::new(format!("Windows display discovery failed: {error}")))?;
    let mut sources = Vec::new();
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: The base MONITORINFO is the first member of the correctly sized buffer.
        if unsafe { GetMonitorInfoW(handle.cast(), (&raw mut info).cast()) } == 0 {
            eprintln!(
                "Windows monitor details unavailable: {}",
                io::Error::last_os_error()
            );
            continue;
        }
        let devices = (0..)
            .map_while(|index| {
                let mut device = DISPLAY_DEVICEW {
                    cb: size_of::<DISPLAY_DEVICEW>() as u32,
                    ..Default::default()
                };
                // SAFETY: GetMonitorInfoW supplies a NUL-terminated device name.
                let found = unsafe {
                    EnumDisplayDevicesW(
                        info.szDevice.as_ptr(),
                        index,
                        &mut device,
                        EDD_GET_DEVICE_INTERFACE_NAME,
                    )
                };
                (found != 0).then_some(device)
            })
            .filter(|device| device.StateFlags & DISPLAY_DEVICE_ACTIVE != 0)
            .collect();
        sources.push(DisplaySource {
            handle: handle.cast(),
            is_primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            devices,
        });
    }
    Ok(sources)
}

fn monitor_id(prefix: &str, path: &str) -> MonitorId {
    MonitorId::new(format!("{prefix}{}", path.to_ascii_lowercase()))
}

fn wide_string(wide: &[u16]) -> String {
    let len = wide
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..len])
}
