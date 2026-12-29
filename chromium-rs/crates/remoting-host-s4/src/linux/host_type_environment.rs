// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/host_type_environment.h` and `.cc`.
//!
//! The environment is the system state that host types look at and change:
//! systemd units, the multi-process host configuration, the host type record
//! and the session routing config. The methods that call `systemctl` block.

use std::path::PathBuf;
use std::process::Command;

use remoting_base_s1::file_path_util_linux::get_multi_process_host_global_config_dir;
use remoting_host_s2::linux::session_routing_config::SessionRoutingConfig;

/// The full path of `systemctl`. It is used in full, since this runs as root.
const SYSTEMCTL_PATH: &str = "/usr/bin/systemctl";

/// The name of the host type record in the multi-process host config
/// directory.
const HOST_TYPE_RECORD_FILE_NAME: &str = "host_type.json";

/// The name of the multi-process host config file. See
/// `kDefaultHostConfigFile`, which is not used so that this does not depend on
/// `//remoting/host`.
const MULTI_PROCESS_CONFIG_FILE_NAME: &str = "host.json";

/// The ASCII whitespace of `base::kWhitespaceASCII`.
fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
}

/// Trims the whitespace of `text` at both ends.
fn trim_whitespace(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// Runs `systemctl` with `args`. Returns true if it exits with 0. The output
/// is not logged, and a failure to start the program is not logged either.
fn run_systemctl(args: &[&str]) -> bool {
    Command::new(SYSTEMCTL_PATH)
        .args(args)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

/// Wraps the system state that host types inspect and modify, so that host type
/// logic can be unit tested. The unit methods run `systemctl` and block.
pub trait HostTypeEnvironment {
    /// Returns the active state of the systemd unit `unit` (for example
    /// `foo@user.service`) as printed by `systemctl is-active`, for example
    /// "active", "activating", "reloading", "deactivating", "inactive" or
    /// "failed". Returns an empty string if the state can't be determined.
    fn get_unit_active_state(&self, unit: &str) -> String;

    /// Returns whether `unit` is running or about to run: its active state (see
    /// `get_unit_active_state()`) is "active", "activating", "reloading" or
    /// "refreshing". Unlike the exit status of `systemctl is-active`, this
    /// includes "activating", for example for a host that is starting up.
    fn is_unit_active(&self, unit: &str) -> bool {
        // See
        // https://www.freedesktop.org/software/systemd/man/latest/systemctl.html
        const ACTIVE_STATES: [&str; 4] = ["active", "activating", "reloading", "refreshing"];
        let state = self.get_unit_active_state(unit);
        ACTIVE_STATES.contains(&state.as_str())
    }

    /// Returns whether `systemctl is-enabled` succeeds for `unit`. This is also
    /// true for states other than `enabled`, for example `static`, `alias` and
    /// `enabled-runtime`.
    fn is_unit_enabled(&self, unit: &str) -> bool;

    /// Enables and starts `unit`. Returns false on failure.
    fn enable_and_start_unit(&mut self, unit: &str) -> bool;

    /// Disables and stops `unit`. Returns false on failure.
    fn disable_and_stop_unit(&mut self, unit: &str) -> bool;

    /// Returns the names of the units that match the glob `unit_pattern` (for
    /// example `foo@*.service`) and are enabled or active (see
    /// `is_unit_active()`). Returns `None` if this can't be determined, so that
    /// callers can fail instead of leaving such a unit behind.
    fn list_enabled_or_active_units(&self, unit_pattern: &str) -> Option<Vec<String>>;

    /// Returns the path of the session routing config file.
    fn session_routing_config_path(&self) -> PathBuf;

    /// Returns the path of the host type record. See
    /// `HostType::WriteHostTypeRecord()`.
    fn host_type_record_path(&self) -> PathBuf;

    /// Returns whether the multi-process host config file exists.
    fn multi_process_config_exists(&self) -> bool;

    /// Returns the UID that must own the session routing config file, the host
    /// type record and their directory: 0 in production. It is passed to
    /// `SessionRoutingConfig::load_and_validate()` and the secure file read.
    fn expected_owner_uid(&self) -> u32;
}

/// The environment on the real system, using `systemctl`.
struct HostTypeEnvironmentImpl;

impl HostTypeEnvironment for HostTypeEnvironmentImpl {
    fn get_unit_active_state(&self, unit: &str) -> String {
        // The state is printed even if the exit code is non-zero, which only
        // means that the unit is not active. A failure to start the program
        // gives an empty state.
        match Command::new(SYSTEMCTL_PATH)
            .args(["is-active", unit])
            .output()
        {
            Ok(output) => {
                let text = String::from_utf8_lossy(&output.stdout);
                trim_whitespace(&text).to_owned()
            }
            Err(_) => String::new(),
        }
    }

    fn is_unit_enabled(&self, unit: &str) -> bool {
        run_systemctl(&["is-enabled", unit])
    }

    fn enable_and_start_unit(&mut self, unit: &str) -> bool {
        run_systemctl(&["enable", "--now", unit])
    }

    fn disable_and_stop_unit(&mut self, unit: &str) -> bool {
        run_systemctl(&["disable", "--now", unit])
    }

    fn list_enabled_or_active_units(&self, unit_pattern: &str) -> Option<Vec<String>> {
        // An enabled unit is loaded, since a target wants it, so listing all
        // loaded units that match the pattern finds the enabled units too. The
        // list may also contain units that are neither enabled nor active, for
        // example units that have stopped but are still loaded, so each one is
        // checked.
        let output = Command::new(SYSTEMCTL_PATH)
            .args([
                "list-units",
                "--all",
                "--plain",
                "--no-legend",
                "--full",
                "--",
                unit_pattern,
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut units = Vec::new();
        for line in text.split('\n').map(trim_whitespace) {
            let first_field = line.split(is_whitespace).find(|field| !field.is_empty());
            if let Some(unit) = first_field {
                if self.is_unit_enabled(unit) || self.is_unit_active(unit) {
                    units.push(unit.to_owned());
                }
            }
        }
        Some(units)
    }

    fn session_routing_config_path(&self) -> PathBuf {
        SessionRoutingConfig::get_default_config_file_path()
    }

    fn host_type_record_path(&self) -> PathBuf {
        get_multi_process_host_global_config_dir().join(HOST_TYPE_RECORD_FILE_NAME)
    }

    fn multi_process_config_exists(&self) -> bool {
        get_multi_process_host_global_config_dir()
            .join(MULTI_PROCESS_CONFIG_FILE_NAME)
            .exists()
    }

    fn expected_owner_uid(&self) -> u32 {
        0
    }
}

/// Creates an environment that operates on the real system with `systemctl`.
pub fn create() -> Box<dyn HostTypeEnvironment> {
    Box::new(HostTypeEnvironmentImpl)
}
