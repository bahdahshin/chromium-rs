// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/it2me/it2me_helpers.{h,cc}`.

use super::it2me_constants::{
    It2MeHostState, HOST_STATE_CONNECTED, HOST_STATE_CONNECTING, HOST_STATE_DISCONNECTED,
    HOST_STATE_DOMAIN_ERROR, HOST_STATE_ERROR, HOST_STATE_RECEIVED_ACCESS_CODE,
    HOST_STATE_REQUESTED_ACCESS_CODE, HOST_STATE_STARTING,
};

/// Provides a human readable name for an `It2MeHostState`. It is used in logs
/// and in host state changed JSON messages.
pub fn it2me_host_state_to_string(host_state: It2MeHostState) -> String {
    let name = match host_state {
        It2MeHostState::Disconnected => HOST_STATE_DISCONNECTED,
        It2MeHostState::Starting => HOST_STATE_STARTING,
        It2MeHostState::RequestedAccessCode => HOST_STATE_REQUESTED_ACCESS_CODE,
        It2MeHostState::ReceivedAccessCode => HOST_STATE_RECEIVED_ACCESS_CODE,
        It2MeHostState::Connecting => HOST_STATE_CONNECTING,
        It2MeHostState::Connected => HOST_STATE_CONNECTED,
        It2MeHostState::Error => HOST_STATE_ERROR,
        It2MeHostState::InvalidDomainError => HOST_STATE_DOMAIN_ERROR,
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_state_names() {
        assert_eq!(
            it2me_host_state_to_string(It2MeHostState::Connected),
            "CONNECTED"
        );
        assert_eq!(
            it2me_host_state_to_string(It2MeHostState::InvalidDomainError),
            "INVALID_DOMAIN_ERROR"
        );
    }
}
