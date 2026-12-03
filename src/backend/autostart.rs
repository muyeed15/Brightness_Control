//! Cross-platform Launch at Startup manager (macOS, Windows, and Linux).

#[cfg(not(windows))]
use self::login_file::AutoLaunch;
#[cfg(windows)]
use auto_launch::{AutoLaunch, AutoLaunchBuilder};

use crate::backend::BackendError;

const APP_NAME: &str = "Brightness Control";

/// Manages OS login/startup registration across macOS, Windows, and Linux.
pub struct AutoStartManager {
    inner: Option<AutoLaunch>,
}

impl AutoStartManager {
    /// Initializes an `AutoStartManager` for the current executable path.
    pub fn new() -> Self {
        let inner = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .and_then(|exe_path| build_auto_launch(APP_NAME, &exe_path).ok());
        Self { inner }
    }

    /// Returns `true` if the application is currently registered to launch at startup.
    pub fn is_enabled(&self) -> bool {
        self.inner
            .as_ref()
            .and_then(|al| al.is_enabled().ok())
            .unwrap_or(false)
    }

    /// Enables or disables launch at startup in the OS configuration.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), BackendError> {
        let Some(al) = &self.inner else {
            return Err(BackendError::new(
                "Unable to resolve executable path for startup registration",
            ));
        };

        let result = if enabled { al.enable() } else { al.disable() };
        result.map_err(|err| BackendError::new(format!("Startup registration failed: {err}")))
    }
}

impl Default for AutoStartManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
fn build_auto_launch(app_name: &str, app_path: &str) -> Result<AutoLaunch, auto_launch::Error> {
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name(app_name);
    builder
        .set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser)
        .set_app_path(&windows_startup_command(app_path));
    builder.build()
}

#[cfg(not(windows))]
fn build_auto_launch(app_name: &str, app_path: &str) -> std::io::Result<AutoLaunch> {
    AutoLaunch::new(app_name, app_path)
}

#[cfg(any(target_os = "linux", test))]
fn desktop_exec(executable: &str) -> String {
    let mut command = String::from("\"");
    for character in executable.chars() {
        match character {
            '%' => command.push_str("%%"),
            '\\' => command.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                command.push_str(r"\\");
                command.push(character);
            }
            '\n' => command.push_str(r"\n"),
            '\r' => command.push_str(r"\r"),
            '\t' => command.push_str(r"\t"),
            _ => command.push(character),
        }
    }
    command.push('"');
    command
}

#[cfg(not(windows))]
mod login_file {
    use std::{
        env, fs,
        io::{self, Write as _},
        path::PathBuf,
    };

    pub(super) struct AutoLaunch {
        entry: PathBuf,
        contents: String,
    }

    impl AutoLaunch {
        pub(super) fn new(name: &str, executable: &str) -> io::Result<Self> {
            #[cfg(target_os = "macos")]
            let (directory, filename, contents) = (
                env::home_dir().map(|home| home.join("Library").join("LaunchAgents")),
                format!("{name}.plist"),
                launch_agent(name, executable),
            );

            #[cfg(not(target_os = "macos"))]
            let (directory, filename, contents) = (
                env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .or_else(|| env::home_dir().map(|home| home.join(".config")))
                    .map(|config| config.join("autostart")),
                format!("{name}.desktop"),
                desktop_entry(name, executable),
            );

            let entry = directory
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "Cannot resolve the user login items directory",
                    )
                })?
                .join(filename);

            Ok(Self { entry, contents })
        }

        pub(super) fn enable(&self) -> io::Result<()> {
            let directory = self.entry.parent().expect("login items directory");
            fs::create_dir_all(directory)?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            file.write_all(self.contents.as_bytes())?;
            file.persist(&self.entry)?;
            Ok(())
        }

        pub(super) fn disable(&self) -> io::Result<()> {
            match fs::remove_file(&self.entry) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }

        pub(super) fn is_enabled(&self) -> io::Result<bool> {
            match fs::read_to_string(&self.entry) {
                Ok(entry) => Ok(!entry.lines().any(|line| line.trim() == "Hidden=true")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(error),
            }
        }
    }

    #[cfg(any(not(target_os = "macos"), test))]
    fn desktop_entry(name: &str, executable: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec={}\nTerminal=false\n",
            super::desktop_exec(executable),
        )
    }

    #[cfg(target_os = "macos")]
    fn launch_agent(name: &str, executable: &str) -> String {
        fn xml_text(text: &str) -> String {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('\r', "&#13;")
        }

        let label = xml_text(name);
        let executable = xml_text(executable);
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{label}</string>
    <key>ProgramArguments</key>
    <array><string>{executable}</string></array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn writes_and_removes_the_user_desktop_entry() {
            let directory = tempfile::tempdir().unwrap();
            let launch = AutoLaunch {
                entry: directory
                    .path()
                    .join("autostart/Brightness Control.desktop"),
                contents: desktop_entry(
                    "Brightness Control",
                    "/tmp/Brightness Control/brightness-control",
                ),
            };
            assert!(!launch.is_enabled().unwrap());
            launch.enable().unwrap();
            assert!(
                fs::read_to_string(&launch.entry)
                    .unwrap()
                    .contains("Exec=\"/tmp/Brightness Control/brightness-control\"")
            );
            assert!(launch.is_enabled().unwrap());
            launch.disable().unwrap();
            launch.disable().unwrap();
            assert!(!launch.is_enabled().unwrap());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn launch_agent_escapes_xml_in_executable_paths() {
            let contents = launch_agent(
                "Brightness Control",
                "/tmp/Build & Test/<app>/brightness-control",
            );
            assert!(
                contents.contains(
                    "<string>/tmp/Build &amp; Test/&lt;app&gt;/brightness-control</string>"
                )
            );
        }
    }
}

#[cfg(any(windows, test))]
fn windows_startup_command(executable: &str) -> String {
    // auto-launch writes its app_path verbatim into the Run command line.
    format!("\"{executable}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_auto_launch_for_valid_path() {
        let result = build_auto_launch("Brightness Control", "/tmp/brightness-control");
        assert!(result.is_ok());
    }

    #[test]
    fn windows_startup_keeps_a_path_with_spaces_as_one_argument() {
        let path = r"C:\Users\Test User\Brightness Control\target\release\brightness-control.exe";
        assert_eq!(
            windows_startup_command(path),
            r#""C:\Users\Test User\Brightness Control\target\release\brightness-control.exe""#
        );
    }

    #[test]
    fn desktop_exec_quotes_spaces_and_escapes_exec_and_desktop_entry_characters() {
        assert_eq!(
            desktop_exec(r#"/tmp/Brightness Control/50% $x\"y"#),
            r#""/tmp/Brightness Control/50%% \\$x\\\\\\"y""#
        );
    }
}
