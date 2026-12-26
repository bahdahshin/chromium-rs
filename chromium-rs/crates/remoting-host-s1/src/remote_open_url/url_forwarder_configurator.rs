// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sets up the URL forwarder, which opens URLs on the client. Ports
//! `remoting/host/remote_open_url/url_forwarder_configurator.{h,cc}`.

use std::rc::Rc;

use chromium_proto::remoting::proto::url_forwarder_control::{
    UrlForwarderControl_SetUpUrlForwarderResponse,
    UrlForwarderControl_SetUpUrlForwarderResponse_State,
};

/// `UrlForwarderConfigurator::SetUpUrlForwarderResponse`.
pub type SetUpUrlForwarderResponse = UrlForwarderControl_SetUpUrlForwarderResponse;

/// `UrlForwarderConfigurator::SetUpUrlForwarderResponse::State`.
pub type SetUpUrlForwarderState = UrlForwarderControl_SetUpUrlForwarderResponse_State;

/// `IsUrlForwarderSetUpCallback`.
pub type IsUrlForwarderSetUpCallback = Box<dyn FnOnce(bool)>;

/// `SetUpUrlForwarderCallback`. It may be called more than once, until the
/// final state is reached.
pub type SetUpUrlForwarderCallback = Rc<dyn Fn(SetUpUrlForwarderState)>;

/// `UrlForwarderConfigurator`.
pub trait UrlForwarderConfigurator {
    /// Runs `callback` with whether the URL forwarder is set up. The callback
    /// may run after this object is destroyed, so it must handle that.
    fn is_url_forwarder_set_up(&mut self, callback: IsUrlForwarderSetUpCallback);

    /// Sets the URL forwarder as the default browser. `callback` gets each state
    /// change of the setup. It may run after this object is destroyed.
    fn set_up_url_forwarder(&mut self, callback: SetUpUrlForwarderCallback);
}

/// The branch of `UrlForwarderConfigurator::Create` for the systems that are
/// neither Linux nor Windows, which includes ChromeOS. It returns null, as the
/// C++ does. The Linux `Create` is defined in `url_forwarder_configurator_linux.cc`,
/// which is not ported, so the Linux build does not call this.
impl dyn UrlForwarderConfigurator {
    pub fn create_unsupported_platform() -> Option<Box<dyn UrlForwarderConfigurator>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_on_unsupported_platform_gives_none() {
        assert!(<dyn UrlForwarderConfigurator>::create_unsupported_platform().is_none());
    }
}
