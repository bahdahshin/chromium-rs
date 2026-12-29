// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_open_url/url_forwarder_configurator_linux.{h,cc}`.
//!
//! The C++ class runs the configuration script on a thread-pool sequence and
//! replies on the sequence of the caller. This port has no task runner: the
//! script runs on the calling thread, and the callbacks run before the method
//! returns. The script is started with `std::process::Command`, which is the
//! `base::LaunchProcess` of the C++.

use std::path::PathBuf;
use std::process::Command;

use chromium_proto::remoting::proto::url_forwarder_control::UrlForwarderControl_SetUpUrlForwarderResponse_State;
use remoting_host_s1::remote_open_url::url_forwarder_configurator::{
    IsUrlForwarderSetUpCallback, SetUpUrlForwarderCallback, UrlForwarderConfigurator,
};

/// `kConfigureUrlForwarderScriptFileName`.
const CONFIGURE_URL_FORWARDER_SCRIPT_FILE_NAME: &str = "configure-url-forwarder";

/// The path of the script: the file next to the executable, which is what
/// `base::DIR_EXE` gives. `None` if the executable's path cannot be found.
fn setup_script_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join(CONFIGURE_URL_FORWARDER_SCRIPT_FILE_NAME))
}

/// `ExecuteConfigScriptWithSwitch()`. Runs the script with `--<switch_name>`
/// and returns true if its exit code is 0.
///
/// If the executable's path cannot be found, this function returns `true`, as
/// the C++ does (its error path returns `-1` from a `bool` function). The C++
/// also logs an error there, which this port does not do.
pub fn execute_config_script_with_switch(switch_name: &str) -> bool {
    let Some(setup_script_path) = setup_script_path() else {
        return true;
    };
    // `base::CommandLine::AppendSwitch` adds the `--` prefix.
    let exit_code = Command::new(setup_script_path)
        .arg(format!("--{switch_name}"))
        .status()
        .ok()
        .and_then(|status| status.code());
    // The C++ starts with an exit code of -1, which is kept if the process
    // cannot be started or ends without an exit code.
    exit_code == Some(0)
}

/// `SetUpForwarderAndGetResponseState()`.
fn set_up_forwarder_and_get_response_state() -> UrlForwarderControl_SetUpUrlForwarderResponse_State
{
    if execute_config_script_with_switch("setup") {
        UrlForwarderControl_SetUpUrlForwarderResponse_State::COMPLETE
    } else {
        UrlForwarderControl_SetUpUrlForwarderResponse_State::FAILED
    }
}

/// `UrlForwarderConfiguratorLinux`.
#[derive(Debug, Default)]
pub struct UrlForwarderConfiguratorLinux;

impl UrlForwarderConfiguratorLinux {
    /// The constructor. The C++ creates a sequenced task runner here, which
    /// this port does not need.
    pub fn new() -> Self {
        Self
    }
}

impl UrlForwarderConfigurator for UrlForwarderConfiguratorLinux {
    /// `IsUrlForwarderSetUp()`: runs the script with `check-setup`.
    fn is_url_forwarder_set_up(&mut self, callback: IsUrlForwarderSetUpCallback) {
        callback(execute_config_script_with_switch("check-setup"));
    }

    /// `SetUpUrlForwarder()`: runs the script with `setup`.
    fn set_up_url_forwarder(&mut self, callback: SetUpUrlForwarderCallback) {
        callback(set_up_forwarder_and_get_response_state());
    }
}

/// `UrlForwarderConfigurator::Create()` on Linux.
pub fn create_url_forwarder_configurator() -> Box<dyn UrlForwarderConfigurator> {
    Box::new(UrlForwarderConfiguratorLinux::new())
}
