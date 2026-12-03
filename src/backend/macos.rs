//! Native macOS display brightness support via CoreGraphics and DisplayServices.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::thread;
use std::time::Duration;
use std::{mem, ptr};

use ddc::commands::GetVcpFeature;
use ddc::{Command, CommandResult, DdcCommandRaw, ErrorCode, VcpValue};
use ddc_macos::Error as DdcError;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::{NSNumber, ns_string};

use crate::backend::BackendError;
use crate::backend::ddc::{PREFIX_DDC, PREFIX_MACOS_BUILTIN};
use crate::domain::monitor::{Brightness, BrightnessControl, MonitorId, MonitorInfo};

type CGDirectDisplayID = u32;
type CGError = i32;

const K_CG_ERROR_SUCCESS: CGError = 0;
const RTLD_LAZY: c_int = 0x1;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetOnlineDisplayList(
        max_displays: u32,
        online_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> CGError;
    fn CGDisplayIsBuiltin(display: CGDirectDisplayID) -> u32;
    fn CGMainDisplayID() -> CGDirectDisplayID;
}

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

type GetBrightnessFn = unsafe extern "C" fn(CGDirectDisplayID, *mut f32) -> i32;
type SetBrightnessFn = unsafe extern "C" fn(CGDirectDisplayID, f32) -> i32;

struct DisplayServices {
    handle: *mut c_void,
    get_brightness: GetBrightnessFn,
    set_brightness: SetBrightnessFn,
}

impl DisplayServices {
    fn load() -> Option<Self> {
        const PATH: &CStr =
            c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
        const GET_SYM: &CStr = c"DisplayServicesGetBrightness";
        const SET_SYM: &CStr = c"DisplayServicesSetBrightness";

        // SAFETY: `PATH`, `GET_SYM`, and `SET_SYM` are valid NUL-terminated static C strings.
        unsafe {
            let handle = dlopen(PATH.as_ptr(), RTLD_LAZY);
            if handle.is_null() {
                return None;
            }

            let get_ptr = dlsym(handle, GET_SYM.as_ptr());
            let set_ptr = dlsym(handle, SET_SYM.as_ptr());
            if get_ptr.is_null() || set_ptr.is_null() {
                dlclose(handle);
                return None;
            }

            Some(Self {
                handle,
                get_brightness: mem::transmute::<*mut c_void, GetBrightnessFn>(get_ptr),
                set_brightness: mem::transmute::<*mut c_void, SetBrightnessFn>(set_ptr),
            })
        }
    }

    fn get(&self, display_id: CGDirectDisplayID) -> Option<f32> {
        let mut level: f32 = 0.0;
        // SAFETY: `get_brightness` is resolved from DisplayServices and `level` is a valid out-pointer.
        let status = unsafe { (self.get_brightness)(display_id, &mut level) };
        if status == 0 { Some(level) } else { None }
    }

    fn set(&self, display_id: CGDirectDisplayID, level: f32) -> Result<(), i32> {
        // SAFETY: `set_brightness` is resolved from DisplayServices.
        let status = unsafe { (self.set_brightness)(display_id, level) };
        if status == 0 { Ok(()) } else { Err(status) }
    }
}

impl Drop for DisplayServices {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was returned by `dlopen`.
            unsafe {
                dlclose(self.handle);
            }
        }
    }
}

fn online_display_ids() -> Result<Vec<CGDirectDisplayID>, BackendError> {
    let mut count = 0;
    // SAFETY: CoreGraphics accepts a null display buffer to query the required capacity.
    let status = unsafe { CGGetOnlineDisplayList(0, ptr::null_mut(), &mut count) };
    check_display_list(status)?;
    if count == 0 {
        return Ok(Vec::new());
    }

    let mut displays = vec![0; count as usize];
    // SAFETY: The display buffer has room for `count` display IDs.
    let status = unsafe { CGGetOnlineDisplayList(count, displays.as_mut_ptr(), &mut count) };
    check_display_list(status)?;
    displays.truncate(count as usize);
    Ok(displays)
}

fn check_display_list(status: CGError) -> Result<(), BackendError> {
    if status == K_CG_ERROR_SUCCESS {
        Ok(())
    } else {
        Err(BackendError::new(format!(
            "macOS display discovery failed (CoreGraphics status {status})."
        )))
    }
}

/// Lists the macOS inventory independently of either brightness service.
pub(crate) fn enumerate_monitors() -> Result<Vec<MonitorInfo>, BackendError> {
    let ids = online_display_ids()?;
    let services = DisplayServices::load();
    // SAFETY: These CoreGraphics queries accept the current online display IDs.
    let main_id = unsafe { CGMainDisplayID() };
    Ok(ids
        .into_iter()
        .map(|display_id| {
            if unsafe { CGDisplayIsBuiltin(display_id) } != 0 {
                let brightness = services
                    .as_ref()
                    .and_then(|service| service.get(display_id))
                    .map(float_to_brightness)
                    .map(BrightnessControl::Available)
                    .unwrap_or_else(|| {
                        eprintln!("DisplayServices could not read brightness for built-in display {display_id}.");
                        BrightnessControl::Unavailable
                    });

                MonitorInfo {
                    id: MonitorId::new(format!("{PREFIX_MACOS_BUILTIN}{display_id}")),
                    name: "Built-in Retina Display".to_owned(),
                    is_primary: display_id == main_id,
                    brightness,
                }
            } else {
                MonitorInfo {
                    id: MonitorId::new(format!("{PREFIX_DDC}{display_id}")),
                    name: format!("External Display ({display_id})"),
                    is_primary: display_id == main_id,
                    brightness: BrightnessControl::Unavailable,
                }
            }
        })
        .collect())
}

/// Adds AppKit's localized names when called from the UI thread. CoreGraphics
/// IDs remain the fallback for online displays absent from AppKit's screen list.
pub(crate) fn name_external_monitors(monitors: &mut [MonitorInfo]) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };

    for screen in NSScreen::screens(main_thread) {
        let Some(number) = screen
            .deviceDescription()
            .objectForKey(ns_string!("NSScreenNumber"))
            .and_then(|number| number.downcast::<NSNumber>().ok())
        else {
            continue;
        };
        let display_id = number.unsignedIntValue();
        let id = MonitorId::new(format!("{PREFIX_DDC}{display_id}"));
        if let Some(monitor) = monitors.iter_mut().find(|monitor| monitor.id == id) {
            let name = screen.localizedName().to_string();
            if !name.trim().is_empty() {
                monitor.name = name;
            }
        }
    }
}

/// Retries malformed DDC replies with more time for the monitor to respond.
pub(crate) fn read_ddc_feature(
    monitor: &mut impl DdcCommandRaw<Error = DdcError>,
    feature: u8,
) -> Result<VcpValue, DdcError> {
    // Reuse the DDC crate's command and reply codecs. The macOS transport still
    // handles the I²C transaction and validates the frame checksum.
    let command = GetVcpFeature::new(feature);
    let mut request = [0; GetVcpFeature::MAX_LEN];
    let request_len = command.encode(&mut request)?;
    let mut read = |wait_ms| {
        let mut frame = [0; VcpValue::MAX_LEN + 3];
        let reply = match monitor.execute_raw(
            &request[..request_len],
            &mut frame,
            Duration::from_millis(wait_ms),
        ) {
            Ok(reply) => reply,
            Err(error) => {
                if matches!(error, DdcError::Ddc(ErrorCode::InvalidChecksum)) {
                    eprintln!(
                        "DDC/CI VCP {feature:#04x}, {wait_ms} ms reply wait, rejected frame {frame:02x?}: {error}"
                    );
                }
                return Err(error);
            }
        };
        // The dependency decodes the reply but does not verify the echoed
        // feature. A delayed reply to another request cannot confirm luminance.
        if let [0x02, _, code, _, _, _, _, _] = reply
            && *code != feature
        {
            return Err(DdcError::Ddc(ErrorCode::InvalidData));
        }
        let value = VcpValue::decode(reply)?;
        // ddc-macos substitutes a constant for the reply's source byte in its
        // checksum calculation and masks the flag bit out of the length byte.
        // Confirm both bytes match the Get VCP reply format before using it.
        if frame[..2] != [0x6e, 0x88] {
            return Err(DdcError::Ddc(ErrorCode::InvalidData));
        }
        Ok(value)
    };

    let first_wait = GetVcpFeature::DELAY_RESPONSE_MS;
    let mut result = read(first_wait);
    for wait_ms in [2 * first_wait, 3 * first_wait] {
        if !matches!(
            result,
            Err(DdcError::Ddc(
                ErrorCode::InvalidChecksum
                    | ErrorCode::InvalidLength
                    | ErrorCode::InvalidOpcode
                    | ErrorCode::InvalidData
            ))
        ) {
            break;
        }
        thread::sleep(Duration::from_millis(ddc::DELAY_COMMAND_FAILED_MS));
        result = read(wait_ms);
    }
    result
}

/// Writes brightness (`0..=100`) to a macOS built-in display via `DisplayServices`.
pub(crate) fn write_builtin_brightness(
    raw_display_id: &str,
    brightness: Brightness,
) -> Result<(), BackendError> {
    let display_id = raw_display_id
        .parse::<CGDirectDisplayID>()
        .map_err(|_| BackendError::new(format!("Invalid macOS display ID '{raw_display_id}'")))?;
    let services = DisplayServices::load()
        .ok_or_else(|| BackendError::new("DisplayServices.framework is unavailable"))?;

    services
        .set(display_id, brightness_to_float(brightness))
        .map_err(|code| {
            BackendError::new(format!(
                "macOS could not set display brightness (DisplayServices status {code})."
            ))
        })
}

/// Converts a normalized `0.0..=1.0` macOS brightness float into [`Brightness`].
pub(crate) fn float_to_brightness(value: f32) -> Brightness {
    Brightness::from_f32(value * 100.0)
}

/// Converts a [`Brightness`] (`0..=100`) into a normalized `0.0..=1.0` macOS float.
pub(crate) fn brightness_to_float(brightness: Brightness) -> f32 {
    (f32::from(brightness.value()) / 100.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    #[derive(Default)]
    struct ProbeTransport {
        replies: VecDeque<Result<[u8; 8], DdcError>>,
        headers: VecDeque<[u8; 2]>,
        waits: Vec<Duration>,
    }

    impl ddc::DdcHost for ProbeTransport {
        type Error = DdcError;
    }

    impl DdcCommandRaw for ProbeTransport {
        fn execute_raw<'a>(
            &mut self,
            request: &[u8],
            frame: &'a mut [u8],
            response_delay: Duration,
        ) -> Result<&'a mut [u8], DdcError> {
            assert_eq!(request, &[0x01, 0x10]);
            self.waits.push(response_delay);
            let reply = self
                .replies
                .pop_front()
                .expect("unexpected probe attempt")?;
            frame[..2].copy_from_slice(&self.headers.pop_front().unwrap_or([0x6e, 0x88]));
            frame[2..2 + reply.len()].copy_from_slice(&reply);
            Ok(&mut frame[2..2 + reply.len()])
        }
    }

    #[test]
    fn checksum_failure_can_recover_with_a_longer_reply_wait() {
        let mut monitor = ProbeTransport {
            replies: [
                Err(DdcError::Ddc(ErrorCode::InvalidChecksum)),
                Ok([0x02, 0, 0x10, 0, 0, 200, 0, 80]),
            ]
            .into(),
            ..Default::default()
        };

        let value = read_ddc_feature(&mut monitor, 0x10).unwrap();
        assert_eq!((value.value(), value.maximum()), (80, 200));
        assert_eq!(monitor.waits, [40, 80].map(Duration::from_millis));
    }

    #[test]
    fn repeated_checksum_failures_stop_after_three_reads() {
        let mut monitor = ProbeTransport {
            replies: VecDeque::from_iter(
                (0..3).map(|_| Err(DdcError::Ddc(ErrorCode::InvalidChecksum))),
            ),
            ..Default::default()
        };

        assert!(matches!(
            read_ddc_feature(&mut monitor, 0x10),
            Err(DdcError::Ddc(ErrorCode::InvalidChecksum))
        ));
        assert_eq!(monitor.waits, [40, 80, 120].map(Duration::from_millis));
    }

    #[test]
    fn unsupported_luminance_reply_stops_without_retrying() {
        let mut monitor = ProbeTransport {
            replies: [Ok([0x02, 1, 0x10, 0, 0, 0, 0, 0])].into(),
            ..Default::default()
        };

        assert!(matches!(
            read_ddc_feature(&mut monitor, 0x10),
            Err(DdcError::Ddc(ErrorCode::Invalid(_)))
        ));
        assert_eq!(monitor.waits, [Duration::from_millis(40)]);
    }

    #[test]
    fn stale_reply_for_a_different_feature_is_not_used_as_luminance() {
        let mut monitor = ProbeTransport {
            replies: [
                Ok([0x02, 0, 0x12, 0, 0, 100, 0, 95]),
                Ok([0x02, 0, 0x10, 0, 0, 100, 0, 50]),
            ]
            .into(),
            ..Default::default()
        };

        let value = read_ddc_feature(&mut monitor, 0x10).unwrap();
        assert_eq!(value.value(), 50);
        assert_eq!(monitor.waits, [40, 80].map(Duration::from_millis));
    }

    #[test]
    fn malformed_frame_header_is_rejected_even_if_transport_accepts_it() {
        let mut monitor = ProbeTransport {
            replies: [
                Ok([0x02, 0, 0x10, 0, 0, 100, 0, 95]),
                Ok([0x02, 0, 0x10, 0, 0, 100, 0, 80]),
                Ok([0x02, 0, 0x10, 0, 0, 100, 0, 50]),
            ]
            .into(),
            headers: [[0x6f, 0x88], [0x6e, 0x08], [0x6e, 0x88]].into(),
            ..Default::default()
        };

        let value = read_ddc_feature(&mut monitor, 0x10).unwrap();
        assert_eq!(value.value(), 50);
        assert_eq!(monitor.waits, [40, 80, 120].map(Duration::from_millis));
    }

    #[test]
    fn float_to_brightness_clamps_and_rounds() {
        assert_eq!(float_to_brightness(-0.2).value(), 0);
        assert_eq!(float_to_brightness(0.0).value(), 0);
        assert_eq!(float_to_brightness(0.504).value(), 50);
        assert_eq!(float_to_brightness(0.756).value(), 76);
        assert_eq!(float_to_brightness(1.0).value(), 100);
        assert_eq!(float_to_brightness(1.5).value(), 100);
    }

    #[test]
    fn brightness_to_float_maps_unit_range() {
        assert!((brightness_to_float(Brightness::new(0)) - 0.0).abs() < f32::EPSILON);
        assert!((brightness_to_float(Brightness::new(50)) - 0.5).abs() < f32::EPSILON);
        assert!((brightness_to_float(Brightness::new(100)) - 1.0).abs() < f32::EPSILON);
    }
}
