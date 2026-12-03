# Brightness Control v2.0.0

A lightweight, cross-platform desktop utility for controlling display brightness across built-in and external monitors, written in Rust with `eframe` and `egui`.

## Features

- **Multi-Monitor Support**: Switch between connected displays using the built-in monitor selector dropdown.
- **Hardware Brightness Control**:
  - **External Monitors**: Uses the Windows Monitor Configuration API on Windows, macOS DDC/CI, and the kernel's I²C device interface on Linux. A background worker coalesces brightness writes during slider drags.
  - **Built-in Displays**: Uses `DisplayServices` and `CoreGraphics` on macOS, the `brightness` crate on Windows, and logind or `/sys/class/backlight` on Linux.
- **Modern Adaptive Theme**: Neutral charcoal Dark mode (default) and high-contrast Light mode with `#FF8900` accent styling.
- **Non-Blocking Update Checker**: Checks the published version once at startup, with manual checks and a link to the download page in **Updates**.
- **Launch at Startup**: Per-user login registration, including XDG Autostart on Linux.
- **Mock UI Mode**: Run with `--mock` to preview and test the UI with simulated displays without hardware DDC/CI monitors.

## Project Structure

```text
src/
├── main.rs            # Application entry point, CLI flags, and viewport configuration
├── app.rs             # Top-level eframe::App coordinator
├── domain/            # Core value types (MonitorInfo, Brightness, AppSettings, Version)
├── backend/           # BrightnessBackend trait and platform/mock implementations
│   ├── autostart.rs   # Cross-platform launch-at-startup manager
│   ├── ddc.rs         # Shared display worker and DDC/CI routing
│   ├── linux.rs       # Linux logind, sysfs backlights, and display I²C
│   ├── linux_drm.rs   # Linux display connector discovery
│   ├── macos.rs       # macOS DisplayServices/CoreGraphics integration
│   ├── mock.rs        # Simulated multi-monitor backend for testing (--mock)
│   ├── updater.rs     # Non-blocking HTTP update checker
│   └── windows.rs     # Windows display inventory and DXVA2 fallback
├── state/             # Pure application state transitions decoupled from egui
└── ui/                # Theme tokens, reusable widgets, and views
    ├── displays_view.rs
    ├── footer.rs
    ├── icon.rs
    ├── settings_view.rs
    ├── theme.rs
    ├── updates_view.rs
    └── widgets.rs
```

## Build and Run

Install [Rust 1.95 or later](https://www.rust-lang.org/tools/install).

```sh
# Run with real hardware display detection
cargo run

# Run with simulated mock displays for UI testing
cargo run -- --mock

# Run unit tests
cargo test

# Build optimized release binary
cargo build --release
```

### Windows

Use the standard [Rust MSVC toolchain](https://rust-lang.github.io/rustup/installation/windows.html) on Windows 10 or 11. Accept rustup's offer to install the **MSVC C++ Build Tools and Windows SDK** if they are missing. The app uses Windows' display APIs and TLS and uses the SDK to embed the executable icon when its resource compiler is available.

From the repository in PowerShell, run `cargo run`. To verify debug and release builds, run:

```powershell
cargo check --locked --all-targets
cargo test --locked
cargo run --locked -- --mock
cargo run --locked
cargo build --release --locked
.\target\release\brightness-control.exe
```

Close each app window before running the next command. With real hardware, check that the built-in panel and each supported external monitor adjust independently. External brightness requires DDC/CI support on both the monitor and the connection. Enable DDC/CI in the monitor menu if available, and try a direct connection and **Extend** mode if a dock or mirrored setup prevents control. Displays without a usable brightness route appear under **Unsupported Monitor**. [Microsoft Monitor Configuration documentation](https://learn.microsoft.com/en-us/windows/win32/monitor/monitor-configuration)

To verify **Launch at startup**, enable it from the release executable at the location you intend to keep it, then sign out and back in. Registration applies to your Windows account. If you move the executable, turn the setting off and back on from the new location.

### Linux

Run `cargo run` from a regular Wayland or X11 desktop session. You need Rust and the usual native linker and C build tools. On Debian or Ubuntu, install them with `sudo apt install build-essential` if missing. On Fedora, use `sudo dnf install gcc glibc-devel`. A working desktop graphics driver and the normal display-session libraries are runtime requirements. Cargo builds this project without the libudev, Fontconfig, or Wayland development packages. The app loads Fontconfig when present and can use its bundled fonts.

```sh
cargo check --locked --all-targets
cargo test --locked
cargo run --locked -- --mock
cargo run --locked
cargo build --release --locked
```

- **Built-in panel**: The driver must expose a backlight under `/sys/class/backlight`. Run from your active local desktop login so logind can authorize brightness changes. On systems without logind, the app can use sysfs when the system already grants your user write access. [logind session API](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html)
- **External monitor**: Enable DDC/CI in the monitor menu if available. The GPU driver must expose the connected display's DDC adapter through DRM. If the adapter exists and `/dev/i2c-*` nodes are missing, load the kernel interface with `sudo modprobe i2c-dev`. If you see **Permission denied**, ask your administrator to grant access to the display adapters through the distro's udev rules. The distro's `ddcutil` package can supply a display-specific rule and the optional `ddcutil detect` diagnostic. Keep running Brightness Control as your regular user. [Kernel interface and permissions](https://www.ddcutil.com/config_steps/) · [Display-only udev access](https://www.ddcutil.com/i2c_permissions/)
- **Diagnostics and startup**: Run from a terminal to see the connector, device path, and hardware error. Detected displays without control appear under **Unsupported Monitor**. Reopen the app after changing hardware access. The **Launch at startup** setting creates a per-user XDG entry for the current executable. Keep it in a stable location, such as the release build, and toggle the setting after moving it.

Loading a kernel module or granting device access requires system authorization and belongs to the system administrator. The app uses the access available to your current login.

### macOS

Run `cargo run` with a native Rust toolchain and the Xcode Command Line Tools. If the tools are missing, install them with `xcode-select --install`. The **Launch at Startup** setting registers the current executable as a per-user LaunchAgent. Use a stable executable path and sign out and back in to verify it.

The app discovers displays at startup on all platforms. Reopen it after connecting or replacing a display. The selector lists controllable displays first and shows unavailable controls under **Unsupported Monitor**. Focus the brightness slider and use the arrow keys to adjust it.

- If the display is absent, check **System Settings → Displays**. Hold **Option** to reveal **Detect Displays** if needed. [Apple display detection help](https://support.apple.com/en-us/102501)
- If the display is under **Unsupported Monitor**, check its on-screen menu for **DDC/CI** and verify that the model supports luminance control. Try a direct connection, such as USB-C or USB-C to DisplayPort, to rule out a dock, adapter, or KVM. DisplayLink and some built-in HDMI paths on Macs can carry video while DDC/CI remains unavailable. [MonitorControl connection notes](https://github.com/MonitorControl/MonitorControl#supported-displays)
- Run `cargo run --locked` from a terminal to see DDC/CI diagnostics. The app retries malformed replies with longer reply waits. If checksum errors persist, close other DDC/CI utilities, wake the display, and reopen the app. On Apple Silicon, `m1ddc display list` followed by `m1ddc display 1 get luminance` can check the same connection independently. Replace `1` with the monitor’s number, or try a known-good direct cable. [Apple Silicon m1ddc usage](https://github.com/waydabber/m1ddc#usage-examples)

## Release checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
cargo build --release --locked
cargo run --locked -- --mock
```

On each supported OS, verify that the release build opens, the keyboard can adjust the selected display, the supported and unsupported groups render correctly, and switching displays targets the right backlight. Verify **Launch at Startup** by signing out and back in. Mock mode covers the UI without actual hardware.

On macOS, run `cargo test --locked -p ddc-macos` to include the regression tests for the local DDC transport patch.

The About and Updates views use the version in `Cargo.toml`. When publishing, upload the tested installers or binaries to the [download page](https://sourceforge.net/projects/brightness-control/files/) before updating the [public version manifest](https://raw.githubusercontent.com/muyeed15/Brightness_Control/main/version.txt). The manifest contains one semantic version.

## License

MIT License. See [LICENSE](LICENSE) for details.
