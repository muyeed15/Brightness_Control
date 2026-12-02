# Brightness Control v2.0.0

A lightweight, cross-platform desktop utility for controlling display brightness across built-in and external monitors, written in Rust with `eframe` and `egui`.

## Features

- **Multi-Monitor Support**: Switch between connected displays using the built-in monitor selector dropdown.
- **Hardware Brightness Control**:
  - **External Monitors (Windows, macOS, Linux)**: Controls DDC/CI-capable displays (VCP `0x10` Luminance) via `ddc-hi` with a non-blocking, debounced background worker thread.
  - **Built-in Displays**: Uses native `DisplayServices` / `CoreGraphics` on macOS and the `brightness` crate (`WMI` on Windows, `/sys/class/backlight` on Linux).
- **Modern Adaptive Theme**: Neutral charcoal Dark mode (default) and high-contrast Light mode with `#FF8900` accent styling.
- **Non-Blocking Update Checker**: Checks the remote version manifest in a background thread once at startup (and manually on demand) with direct browser download links.
- **Launch at Startup**: Cross-platform login registration across Windows, macOS, and Linux via `auto-launch`.
- **Mock UI Mode**: Run with `--mock` to preview and test the UI with simulated displays without hardware DDC/CI monitors.

## Project Structure

```text
src/
├── main.rs            # Application entry point, CLI flags, and viewport configuration
├── app.rs             # Top-level eframe::App coordinator
├── domain/            # Core value types (MonitorInfo, Brightness, AppSettings, Version)
├── backend/           # BrightnessBackend trait and platform/mock implementations
│   ├── autostart.rs   # Cross-platform launch-at-startup manager
│   ├── ddc.rs         # Unified DDC/CI + built-in display backend with debounced worker
│   ├── macos.rs       # macOS DisplayServices/CoreGraphics integration
│   ├── mock.rs        # Simulated multi-monitor backend for testing (--mock)
│   └── updater.rs     # Non-blocking HTTP update checker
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

Prerequisites: [Rust toolchain](https://www.rust-lang.org/tools/install) (Edition 2024).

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

## License

MIT License. See [LICENSE](LICENSE) for details.
