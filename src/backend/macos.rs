//! Native macOS display brightness support via CoreGraphics and DisplayServices.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem;

use crate::domain::monitor::{Brightness, MonitorId, MonitorInfo};

/// Prefix for macOS CoreGraphics/DisplayServices monitor IDs.
pub(crate) const PREFIX_MACOS_BUILTIN: &str = "macos-builtin:";

type CGDirectDisplayID = u32;
type CGError = i32;

const K_CG_ERROR_SUCCESS: CGError = 0;
const RTLD_LAZY: c_int = 0x1;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut CGDirectDisplayID,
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

fn active_display_ids() -> Vec<CGDirectDisplayID> {
    let mut displays = [0_u32; 16];
    let mut count: u32 = 0;

    // SAFETY: `displays` has capacity 16 and `count` is a valid out-pointer.
    let err =
        unsafe { CGGetActiveDisplayList(displays.len() as u32, displays.as_mut_ptr(), &mut count) };

    if err != K_CG_ERROR_SUCCESS {
        return Vec::new();
    }

    let valid_count = (count as usize).min(displays.len());
    displays[..valid_count].to_vec()
}

/// Enumerates built-in macOS displays controllable via `DisplayServices.framework`.
pub(crate) fn enumerate_builtin_monitors() -> Vec<MonitorInfo> {
    let Some(services) = DisplayServices::load() else {
        return Vec::new();
    };

    // SAFETY: Pure CoreGraphics query returning the current main display ID.
    let main_id = unsafe { CGMainDisplayID() };
    let mut monitors = Vec::new();

    for display_id in active_display_ids() {
        // SAFETY: Pure CoreGraphics query on an active display ID.
        let is_builtin = unsafe { CGDisplayIsBuiltin(display_id) } != 0;
        if !is_builtin {
            continue;
        }

        let Some(level) = services.get(display_id) else {
            continue;
        };

        monitors.push(MonitorInfo {
            id: MonitorId::new(format!("{PREFIX_MACOS_BUILTIN}{display_id}")),
            name: "Built-in Retina Display".to_owned(),
            is_primary: display_id == main_id || monitors.is_empty(),
            brightness: float_to_brightness(level),
        });
    }

    monitors
}

/// Writes brightness (`0..=100`) to a macOS built-in display via `DisplayServices`.
pub(crate) fn write_builtin_brightness(raw_display_id: &str, brightness: Brightness) {
    let Ok(display_id) = raw_display_id.parse::<CGDirectDisplayID>() else {
        eprintln!("Invalid macOS display ID: '{raw_display_id}'");
        return;
    };

    let Some(services) = DisplayServices::load() else {
        eprintln!("DisplayServices.framework unavailable");
        return;
    };

    let level = brightness_to_float(brightness);
    if let Err(code) = services.set(display_id, level) {
        eprintln!("DisplayServicesSetBrightness failed for display {display_id}: status {code}");
    }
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
    use super::*;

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
