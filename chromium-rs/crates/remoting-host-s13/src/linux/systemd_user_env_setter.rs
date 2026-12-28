// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/systemd_user_env_setter.{h,cc}`.
//!
//! The C++ talks to the user's systemd through `sd-bus`, reads the file system
//! and sets environment variables. Those calls are the trait
//! [`UserSession`]. The logic around them is ported here: the wait for the
//! user bus, the parsing of the `Environment` property, the choice of the
//! PipeWire socket, and the timeout. Log messages are not ported.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;

/// `kTimeout`.
const TIMEOUT: Duration = Duration::from_secs(10);
/// `kPollInterval`.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// `base::EnvironmentMap`: the variables of the systemd user manager.
pub type EnvironmentMap = BTreeMap<String, String>;

/// `SdBusError`: the error of a D-Bus call. The message is the D-Bus error
/// message, if there is one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdBusError {
    message: Option<String>,
}

impl SdBusError {
    /// Creates an error with the given message.
    pub fn new(message: Option<String>) -> Self {
        Self { message }
    }

    /// The error message (`error->message`), if there is one.
    pub fn get(&self) -> Option<&str> {
        self.message.as_deref()
    }
}

/// Why the `Environment` property could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvironmentError {
    /// `sd_bus_get_property()` failed. The error is the D-Bus error, or the
    /// `strerror` text of the error code when it has no message.
    GetProperty(SdBusError),
    /// The `Environment` array could not be entered. The message is the
    /// `strerror` of the error code.
    EnterContainer(String),
}

/// What the C++ does with systemd and the process. A real implementation calls
/// `sd_bus_open_user()`, `sd_bus_get_property()`, `setenv()` and the file
/// system. A test implementation can run without them.
pub trait UserSession {
    /// `getuid()`.
    fn uid(&self) -> u32;
    /// `base::TimeTicks::Now()`.
    fn now(&self) -> Instant;
    /// `base::PlatformThread::Sleep()`.
    fn sleep(&mut self, duration: Duration);
    /// `base::PathExists()`.
    fn path_exists(&self, path: &Path) -> bool;
    /// `setenv(name, value, /*replace=*/true)`.
    fn set_env(&mut self, name: &str, value: &str);
    /// `sd_bus_open_user()`. The error is the `strerror` text of the code.
    fn open_user_bus(&mut self) -> Result<(), String>;
    /// `sd_bus_get_property()` for the `Environment` property of
    /// `org.freedesktop.systemd1.Manager`. Returns the strings of the array,
    /// each one `NAME=value`. The strings are only read through a successful
    /// `enter_container` in the C++.
    fn get_environment_property(&mut self) -> Result<Vec<String>, EnvironmentError>;
}

/// `ParseEnvironment`: splits each `NAME=value` string at its first `=`.
/// Entries without `=`, or with an empty name, are skipped. A later entry with
/// the same name replaces the earlier one.
pub fn parse_environment(entries: &[String]) -> EnvironmentMap {
    let mut env_map = EnvironmentMap::new();
    for entry in entries {
        if let Some((name, value)) = entry.split_once('=') {
            if !name.is_empty() {
                env_map.insert(name.to_string(), value.to_string());
            }
        }
    }
    env_map
}

/// `GetPipeWireSocketPath`. Returns an empty path when no runtime directory is
/// known.
pub fn get_pipewire_socket_path(env_map: &EnvironmentMap) -> PathBuf {
    // The default PipeWire socket is $XDG_RUNTIME_DIR/pipewire-0, but it may be
    // overridden by $PIPEWIRE_REMOTE and $PIPEWIRE_RUNTIME_DIR.
    let mut socket_name = "pipewire-0".to_string();
    if let Some(remote) = env_map.get("PIPEWIRE_REMOTE").filter(|v| !v.is_empty()) {
        socket_name = remote.clone();
    }
    let socket_path = Path::new(&socket_name);
    if socket_path.is_absolute() {
        return socket_path.to_path_buf();
    }
    let runtime_dir = match env_map
        .get("PIPEWIRE_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
    {
        Some(dir) => Some(dir.as_str()),
        None => env_map
            .get("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(String::as_str),
    };
    match runtime_dir {
        Some(dir) => Path::new(dir).join(socket_name),
        // The C++ logs a warning here.
        None => PathBuf::new(),
    }
}

/// `SetSystemdUserEnvironment`. Waits for the user bus, then copies the
/// environment of the systemd user manager into this process. The copy happens
/// once the display and, on Wayland, the PipeWire socket are ready.
pub fn set_systemd_user_environment(session: &mut dyn UserSession) -> Result<(), Loggable> {
    let dbus_socket = PathBuf::from(format!("/run/user/{}/bus", session.uid()));
    let deadline = session.now() + TIMEOUT;
    let mut is_initial_poll = true;
    while session.now() < deadline {
        if is_initial_poll {
            is_initial_poll = false;
        } else {
            session.sleep(POLL_INTERVAL);
        }
        if !session.path_exists(&dbus_socket) {
            // The C++ logs that the socket is not ready and retries.
            continue;
        }
        let dbus_address = format!("unix:path={}", dbus_socket.display());
        session.set_env("DBUS_SESSION_BUS_ADDRESS", &dbus_address);
        if session.open_user_bus().is_err() {
            // The C++ logs the error and retries.
            continue;
        }
        let entries = match session.get_environment_property() {
            Ok(entries) => entries,
            Err(EnvironmentError::GetProperty(_)) => {
                // The C++ logs the error and retries.
                continue;
            }
            Err(EnvironmentError::EnterContainer(message)) => {
                return Err(Loggable::new(
                    from_here!(),
                    format!("Failed to enter Environment container: {message}"),
                ));
            }
        };
        let env_map = parse_environment(&entries);

        // The compositor isn't immediately ready after the session is created,
        // so the environment is polled until WAYLAND_DISPLAY or DISPLAY shows.
        let is_wayland = env_map.get("XDG_SESSION_TYPE").map(String::as_str) == Some("wayland");
        let ready = (is_wayland && env_map.contains_key("WAYLAND_DISPLAY"))
            || (!is_wayland && env_map.contains_key("DISPLAY"));
        if !ready {
            // The C++ logs that the display is not there and retries.
            continue;
        }
        if is_wayland {
            let pw_socket = get_pipewire_socket_path(&env_map);
            if !pw_socket.as_os_str().is_empty() && !session.path_exists(&pw_socket) {
                // The C++ logs that the PipeWire socket is not ready.
                continue;
            }
            // Otherwise the C++ logs a warning and skips the check.
        }
        for (key, value) in &env_map {
            session.set_env(key, value);
        }
        return Ok(());
    }
    Err(Loggable::new(
        from_here!(),
        "Timeout waiting for DISPLAY, WAYLAND_DISPLAY, or PipeWire socket in systemd environment."
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn parse_environment_splits_at_first_equals() {
        let env = parse_environment(&strings(&["A=1", "B=x=y", "=skip", "NOEQ", "A=2"]));
        assert_eq!(env.len(), 2);
        assert_eq!(env["A"], "2");
        assert_eq!(env["B"], "x=y");
    }

    #[test]
    fn pipewire_socket_defaults_to_runtime_dir() {
        let mut env = EnvironmentMap::new();
        assert_eq!(get_pipewire_socket_path(&env), PathBuf::new());
        env.insert("XDG_RUNTIME_DIR".into(), "/run/user/1000".into());
        assert_eq!(
            get_pipewire_socket_path(&env),
            PathBuf::from("/run/user/1000/pipewire-0")
        );
        env.insert("PIPEWIRE_RUNTIME_DIR".into(), "/tmp/pw".into());
        assert_eq!(
            get_pipewire_socket_path(&env),
            PathBuf::from("/tmp/pw/pipewire-0")
        );
        env.insert("PIPEWIRE_REMOTE".into(), "custom".into());
        assert_eq!(
            get_pipewire_socket_path(&env),
            PathBuf::from("/tmp/pw/custom")
        );
        env.insert("PIPEWIRE_REMOTE".into(), "/abs/socket".into());
        assert_eq!(get_pipewire_socket_path(&env), PathBuf::from("/abs/socket"));
    }

    #[test]
    fn pipewire_socket_ignores_empty_values() {
        let mut env = EnvironmentMap::new();
        env.insert("PIPEWIRE_RUNTIME_DIR".into(), String::new());
        env.insert("XDG_RUNTIME_DIR".into(), "/run/x".into());
        env.insert("PIPEWIRE_REMOTE".into(), String::new());
        assert_eq!(
            get_pipewire_socket_path(&env),
            PathBuf::from("/run/x/pipewire-0")
        );
    }
}
