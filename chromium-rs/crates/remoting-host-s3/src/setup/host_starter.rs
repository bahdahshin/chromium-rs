// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/host_starter.h` and `.cc`.
//!
//! `HostStarter::Params` has move-only operations in C++. In Rust the struct
//! is moved by value, so no operations are written for it.

/// `HostStarter::Result`: the outcome of `HostStarter::start_host()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostStarterResult {
    NetworkError,
    OauthError,
    PermissionDenied,
    RegistrationError,
    StartComplete,
    StartError,
}

/// `HostStarter::Params`: the settings for a new host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostStarterParams {
    /// Unique ID (GUID) used for the new host entry in the Directory.
    pub id: String,
    /// A user-friendly name which will be displayed in the website UI.
    pub name: String,
    /// 6+ digit PIN which is provided when accessing this machine remotely.
    pub pin: String,
    /// An OAuth2 authorization code generated for `owner_email`, which is used
    /// to associate the new host instance with that account in the Directory.
    pub auth_code: String,
    /// URL used to retrieve an OAuth2 access token using `auth_code`.
    pub redirect_url: String,
    /// `owner_email` and `username` associate the host with one user account.
    /// Only one of them is set, depending on how the host is configured.
    ///
    /// Gaia account via OAuth: `auth_code` is set, and `owner_email` is
    /// optional. If it is set, it is used to check that `auth_code` was
    /// generated for that account.
    ///
    /// Corp user account: `username` is set, and `owner_email` is empty.
    ///
    /// Cloud user account: `owner_email` is set.
    pub owner_email: String,
    /// The corp username. See `owner_email`.
    pub username: String,
    /// The API key to use when calling the cloud registration service. Not set
    /// for public, corp, or legacy cloud configurations.
    pub api_key: String,
    /// Whether to enable crash reporting. The default is true, and it can be
    /// turned off with a command line parameter.
    pub enable_crash_reporting: bool,
}

impl Default for HostStarterParams {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            pin: String::new(),
            auth_code: String::new(),
            redirect_url: String::new(),
            owner_email: String::new(),
            username: String::new(),
            api_key: String::new(),
            enable_crash_reporting: true,
        }
    }
}

/// Registers a new host with the Chromoting service and starts it.
pub trait HostStarter {
    /// Starts a host with `params`. `on_done` runs once with the result.
    fn start_host(
        &mut self,
        params: HostStarterParams,
        on_done: Box<dyn FnOnce(HostStarterResult)>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_params_enable_crash_reporting() {
        let params = HostStarterParams::default();
        assert!(params.enable_crash_reporting);
        assert!(params.id.is_empty());
        assert!(params.api_key.is_empty());
    }
}
