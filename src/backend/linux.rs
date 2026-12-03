//! Linux backlights and DDC/CI on kernel-exposed display adapters.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write as _},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Component, Path},
    time::Duration,
};

use ddc_hi::{Backend, Ddc as _, DisplayInfo, VcpValue};
use ddc_i2c::I2cDeviceDdc;
use zbus::blocking::{Connection, Proxy, connection::Builder};

use crate::backend::{
    BackendError,
    ddc::{DdcCandidate, PREFIX_BUILTIN, PREFIX_DDC, display_name},
    linux_drm::{self, Connector},
};
use crate::domain::monitor::{Brightness, BrightnessControl, MonitorId, MonitorInfo};

const BACKLIGHT: &str = "/sys/class/backlight";
const DRM: &str = "/sys/class/drm";
const LOGIN1: &str = "org.freedesktop.login1";
const SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";
const SESSION_INTERFACE: &str = "org.freedesktop.login1.Session";

pub(super) fn enumerate_monitors() -> Result<Vec<MonitorInfo>, BackendError> {
    let mut monitors = enumerate_backlights();
    let has_backlight = !monitors.is_empty();
    match linux_drm::connected(Path::new(DRM)) {
        Ok(connectors) => {
            for connector in connectors {
                if connector.internal && has_backlight {
                    continue;
                }
                monitors.push(MonitorInfo {
                    id: connector_id(&connector),
                    name: connector_name(&connector),
                    is_primary: monitors.is_empty(),
                    brightness: BrightnessControl::Unavailable,
                });
            }
        }
        Err(error) if monitors.is_empty() => {
            return Err(BackendError::new(format!(
                "Linux DRM discovery failed: {error}"
            )));
        }
        Err(error) => eprintln!("Linux DRM discovery failed: {error}"),
    }
    Ok(monitors)
}

pub(super) fn enumerate_ddc() -> Result<Vec<DdcCandidate>, BackendError> {
    let connectors = linux_drm::connected(Path::new(DRM))
        .map_err(|error| BackendError::new(format!("Linux DRM discovery failed: {error}")))?;
    let mut candidates = Vec::new();
    for connector in connectors.iter().filter(|connector| !connector.internal) {
        let Some(bus) = linux_drm::unique_ddc_bus(&connectors, connector) else {
            eprintln!(
                "Linux display '{}' has no unique DRM DDC/I²C adapter.",
                connector.name
            );
            continue;
        };
        let path = format!("/dev/i2c-{bus}");
        match ddc_i2c::from_i2c_device(&path) {
            Ok(handle) => candidates.push(DdcCandidate {
                id: connector_id(connector),
                name: None,
                handle,
            }),
            Err(error) => eprintln!(
                "Linux display '{}': cannot open {path} for DDC/CI: {error}",
                connector.name
            ),
        }
    }
    Ok(candidates)
}

pub(super) fn read_ddc_feature(handle: &mut I2cDeviceDdc, feature: u8) -> Result<VcpValue, String> {
    // ddc-i2c 0.2.2 can index past the checksum on a malformed length byte.
    // Keep the worker alive and discard that handle if the driver panics.
    catch_unwind(AssertUnwindSafe(|| handle.get_vcp_feature(feature)))
        .map_err(|_| "The Linux DDC/CI driver rejected a malformed reply.".to_owned())?
        .map_err(|error| error.to_string())
}

fn connector_id(connector: &Connector) -> MonitorId {
    MonitorId::new(format!("{PREFIX_DDC}{}", connector.name))
}

fn connector_name(connector: &Connector) -> String {
    fs::read(connector.path.join("edid"))
        .ok()
        .filter(|edid| edid.len() >= 128)
        .and_then(|edid| {
            DisplayInfo::from_edid(Backend::I2cDevice, connector.name.clone(), edid).ok()
        })
        .map(|info| display_name(&info))
        .unwrap_or_else(|| connector.name.clone())
}

fn enumerate_backlights() -> Vec<MonitorInfo> {
    let entries = match fs::read_dir(BACKLIGHT) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("Cannot enumerate Linux backlights: {error}");
            }
            return Vec::new();
        }
    };
    let mut devices: Vec<_> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    devices.sort();
    let logind_available = !devices.is_empty()
        && logind_session_active().unwrap_or_else(|error| {
            eprintln!("Linux logind backlight session unavailable: {error}");
            false
        });
    devices.into_iter().enumerate().map(|(index, device)| {
        let directory = Path::new(BACKLIGHT).join(&device);
        let brightness = match backlight_percent(&directory) {
            Ok(level) if logind_available || OpenOptions::new().write(true).open(directory.join("brightness")).is_ok() => {
                BrightnessControl::Available(level)
            }
            Ok(_) => {
                eprintln!("Linux backlight '{device}' requires an active logind session or write access already granted by the system.");
                BrightnessControl::Unavailable
            }
            Err(error) => {
                eprintln!("Cannot read Linux backlight '{device}': {error}");
                BrightnessControl::Unavailable
            }
        };
        MonitorInfo {
            id: MonitorId::new(format!("{PREFIX_BUILTIN}{device}")),
            name: format!("Built-in Display ({device})"),
            is_primary: index == 0,
            brightness,
        }
    }).collect()
}

fn backlight_percent(directory: &Path) -> io::Result<Brightness> {
    let max = max_brightness(directory)?;
    let current = read_value(&directory.join("actual_brightness"))
        .or_else(|_| read_value(&directory.join("brightness")))?;
    let percent = u64::from(current.min(max)) * 100 / u64::from(max);
    Ok(Brightness::new(percent as u8))
}

fn max_brightness(directory: &Path) -> io::Result<u32> {
    let maximum = read_value(&directory.join("max_brightness"))?;
    if maximum == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "maximum brightness is zero",
        ));
    }
    Ok(maximum)
}

fn read_value(path: &Path) -> io::Result<u32> {
    fs::read_to_string(path)?
        .trim()
        .parse()
        .map_err(io::Error::other)
}

fn logind_connection() -> zbus::Result<Connection> {
    Builder::system()?
        .method_timeout(Duration::from_secs(2))
        .build()
}

fn logind_session_active() -> zbus::Result<bool> {
    let connection = logind_connection()?;
    let session = Proxy::new(&connection, LOGIN1, SESSION_PATH, SESSION_INTERFACE)?;
    session.get_property("Active")
}

pub(super) fn write_brightness(device: &str, brightness: Brightness) -> Result<(), BackendError> {
    let mut components = Path::new(device).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(BackendError::new("Invalid Linux backlight device name."));
    }
    let directory = Path::new(BACKLIGHT).join(device);
    let max = max_brightness(&directory).map_err(|error| {
        BackendError::new(format!("Cannot read Linux backlight '{device}': {error}"))
    })?;
    let value = (u64::from(brightness.value()) * u64::from(max) / 100) as u32;
    let result = logind_connection().and_then(|connection| {
        connection.call_method(
            Some(LOGIN1),
            SESSION_PATH,
            Some(SESSION_INTERFACE),
            "SetBrightness",
            &("backlight", device, value),
        )
    });
    if let Err(logind_error) = result {
        OpenOptions::new().write(true).truncate(true).open(directory.join("brightness"))
            .and_then(|mut file| write!(file, "{value}"))
            .map_err(|error| BackendError::new(format!(
                "Could not set Linux backlight '{device}': logind: {logind_error}; sysfs: {error}"
            )))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backlight_uses_requested_value_when_actual_is_unavailable() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("max_brightness"), "200").unwrap();
        fs::write(directory.path().join("brightness"), "130").unwrap();
        assert_eq!(backlight_percent(directory.path()).unwrap().value(), 65);
        fs::write(directory.path().join("actual_brightness"), "110").unwrap();
        assert_eq!(backlight_percent(directory.path()).unwrap().value(), 55);
        fs::write(directory.path().join("max_brightness"), "0").unwrap();
        assert!(backlight_percent(directory.path()).is_err());
    }

    #[test]
    fn backlight_rejects_paths_instead_of_device_names() {
        assert!(write_brightness("../leds/keyboard", Brightness::new(45)).is_err());
    }
}
