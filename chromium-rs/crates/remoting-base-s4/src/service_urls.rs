// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/service_urls.h` and `remoting/base/service_urls.cc`.
//!
//! [`ServiceUrls`] holds the endpoints of the services that the host uses,
//! except Gaia. A debug build can change them with command line switches.
//!
//! The C++ singleton is a process-wide `OnceLock` here. The command line is
//! not global in this workspace, so the first call to
//! [`ServiceUrls::get_instance`] passes the command line to use, which is
//! [`for_current_process`] for the process, or `None` when there is none.
//!
//! The endpoint of the Corp API, and its switch, exist only in the internal
//! build (`REMOTING_INTERNAL`). This port is not that build, so the endpoint is
//! empty. The `LOG(WARNING)` lines of the debug build are not ported.

use std::sync::OnceLock;

use chromium_base::command_line::CommandLine;

// The endpoints of a release build (`NDEBUG`).
#[cfg(not(debug_assertions))]
const FTL_SERVER_ENDPOINT: &str = "instantmessaging-pa.googleapis.com";
#[cfg(not(debug_assertions))]
const REMOTING_CLOUD_PUBLIC_ENDPOINT: &str = "remotingcloud.googleapis.com";
#[cfg(not(debug_assertions))]
const REMOTING_CLOUD_PRIVATE_ENDPOINT: &str = "remotingcloud-pa.googleapis.com";
#[cfg(not(debug_assertions))]
const REMOTING_SERVER_ENDPOINT: &str = "remotedesktop-pa.googleapis.com";

// The endpoints of a debug build (not `NDEBUG`): the autopush environment.
#[cfg(debug_assertions)]
const FTL_SERVER_ENDPOINT: &str = "tachyon-playground-autopush-grpc.sandbox.googleapis.com";
#[cfg(debug_assertions)]
const REMOTING_CLOUD_PUBLIC_ENDPOINT: &str = "autopush-remotingcloud.sandbox.googleapis.com";
#[cfg(debug_assertions)]
const REMOTING_CLOUD_PRIVATE_ENDPOINT: &str = "autopush-remotingcloud-pa.sandbox.googleapis.com";
#[cfg(debug_assertions)]
const REMOTING_SERVER_ENDPOINT: &str = "autopush-remotedesktop-pa.sandbox.googleapis.com";

// The command line switches of a debug build.
#[cfg(debug_assertions)]
const FTL_SERVER_ENDPOINT_SWITCH: &str = "ftl-server-endpoint";
#[cfg(debug_assertions)]
const REMOTING_CLOUD_PUBLIC_ENDPOINT_SWITCH: &str = "remoting-cloud-public-endpoint";
#[cfg(debug_assertions)]
const REMOTING_CLOUD_PRIVATE_ENDPOINT_SWITCH: &str = "remoting-cloud-private-endpoint";
#[cfg(debug_assertions)]
const REMOTING_SERVER_ENDPOINT_SWITCH: &str = "remoting-server-endpoint";

/// The command line of this process, built from the arguments of the process as
/// `CommandLine::ForCurrentProcess()` is built from the arguments of `main`.
/// An argument that is not UTF-8 is converted with replacement characters.
pub fn for_current_process() -> CommandLine {
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    CommandLine::from_argv(args.iter().map(String::as_str))
}

/// The URLs of the services used by the host, except Gaia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceUrls {
    ftl_server_endpoint: String,
    remoting_cloud_public_endpoint: String,
    remoting_cloud_private_endpoint: String,
    remoting_corp_endpoint: String,
    // The default endpoint for any host that is not running on a Corp or Cloud
    // machine.
    remoting_server_endpoint: String,
}

impl ServiceUrls {
    /// Creates the URLs of a process whose command line is `command_line`, or
    /// that has no command line if it is `None`.
    pub fn new(command_line: Option<&CommandLine>) -> Self {
        let mut urls = Self {
            ftl_server_endpoint: FTL_SERVER_ENDPOINT.to_string(),
            remoting_cloud_public_endpoint: REMOTING_CLOUD_PUBLIC_ENDPOINT.to_string(),
            remoting_cloud_private_endpoint: REMOTING_CLOUD_PRIVATE_ENDPOINT.to_string(),
            // Only the internal build has a Corp endpoint.
            remoting_corp_endpoint: String::new(),
            remoting_server_endpoint: REMOTING_SERVER_ENDPOINT.to_string(),
        };
        if let Some(command_line) = command_line {
            urls.apply_switches(command_line);
        }
        urls
    }

    /// The process-wide instance. It is created by the first call, from the
    /// command line that is passed to that call.
    pub fn get_instance(command_line: Option<&CommandLine>) -> &'static ServiceUrls {
        static INSTANCE: OnceLock<ServiceUrls> = OnceLock::new();
        INSTANCE.get_or_init(|| ServiceUrls::new(command_line))
    }

    /// The endpoint of the FTL server.
    pub fn ftl_server_endpoint(&self) -> &str {
        &self.ftl_server_endpoint
    }

    /// The endpoint of the Remoting Cloud public API.
    pub fn remoting_cloud_public_endpoint(&self) -> &str {
        &self.remoting_cloud_public_endpoint
    }

    /// The endpoint of the Remoting Cloud private API.
    pub fn remoting_cloud_private_endpoint(&self) -> &str {
        &self.remoting_cloud_private_endpoint
    }

    /// The endpoint of the Corp API. Empty in this build.
    pub fn remoting_corp_endpoint(&self) -> &str {
        &self.remoting_corp_endpoint
    }

    /// The default remoting server endpoint.
    pub fn remoting_server_endpoint(&self) -> &str {
        &self.remoting_server_endpoint
    }

    /// Sets the endpoints from the switches of a debug build. A switch that is
    /// not set keeps the default.
    #[cfg(debug_assertions)]
    fn apply_switches(&mut self, command_line: &CommandLine) {
        if command_line.has_switch(FTL_SERVER_ENDPOINT_SWITCH) {
            self.ftl_server_endpoint = command_line
                .switch_value(FTL_SERVER_ENDPOINT_SWITCH)
                .to_string();
        }
        if command_line.has_switch(REMOTING_SERVER_ENDPOINT_SWITCH) {
            self.remoting_server_endpoint = command_line
                .switch_value(REMOTING_SERVER_ENDPOINT_SWITCH)
                .to_string();
        }
        if command_line.has_switch(REMOTING_CLOUD_PUBLIC_ENDPOINT_SWITCH) {
            self.remoting_cloud_public_endpoint = command_line
                .switch_value(REMOTING_CLOUD_PUBLIC_ENDPOINT_SWITCH)
                .to_string();
        }
        if command_line.has_switch(REMOTING_CLOUD_PRIVATE_ENDPOINT_SWITCH) {
            self.remoting_cloud_private_endpoint = command_line
                .switch_value(REMOTING_CLOUD_PRIVATE_ENDPOINT_SWITCH)
                .to_string();
        }
    }

    /// A release build does not read the switches.
    #[cfg(not(debug_assertions))]
    fn apply_switches(&mut self, _command_line: &CommandLine) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_command_line() {
        let urls = ServiceUrls::new(None);
        assert_eq!(urls.remoting_corp_endpoint(), "");
        assert_eq!(urls.remoting_server_endpoint(), REMOTING_SERVER_ENDPOINT);
        assert_eq!(urls.ftl_server_endpoint(), FTL_SERVER_ENDPOINT);
    }
}
