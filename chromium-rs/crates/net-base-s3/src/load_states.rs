// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/load_states.h` and `net/base/load_states_list.h`.

/// `net::LoadState`: the lengthy periods of time that a resource load may be
/// blocked and unable to make progress. The values are the C++ values, from
/// `LOAD_STATE(label, value)` in `load_states_list.h`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum LoadState {
    /// Not started, or idle waiting for the consumer to move things along.
    #[default]
    Idle = 0,
    /// A socket pool group is below its per-group limit, but the per-pool limit
    /// stops a new socket from being created.
    WaitingForStalledSocketPool = 1,
    /// A socket pool group has reached its maximum number of sockets.
    WaitingForAvailableSocket = 2,
    /// The delegate has chosen to block the request before it is sent.
    WaitingForDelegate = 3,
    /// Blocked waiting for access to a resource in the cache.
    WaitingForCache = 4,
    /// Obsolete. AppCache is no longer supported. The value is kept.
    ObsoleteWaitingForAppcache = 5,
    /// Blocked waiting for the PAC script to be downloaded.
    DownloadingPacFile = 6,
    /// Blocked waiting for a PAC script to return a proxy to use.
    ResolvingProxyForUrl = 7,
    /// Blocked waiting for a PAC script, which is resolving a host.
    ResolvingHostInPacFile = 8,
    /// Establishing a tunnel through the proxy server.
    EstablishingProxyTunnel = 9,
    /// Blocked waiting for a host name to be resolved.
    ResolvingHost = 10,
    /// Blocked waiting for a TCP connection or other network connection.
    Connecting = 11,
    /// Blocked waiting for the SSL handshake to complete.
    SslHandshake = 12,
    /// Blocked waiting to upload the request.
    SendingRequest = 13,
    /// Blocked waiting for the response to the request.
    WaitingForResponse = 14,
    /// Blocked waiting for a read of the response body to complete.
    ReadingResponse = 15,
}

/// `net::LoadStateWithParam`: a load state with a text parameter that says
/// more, such as the description of what a delegate is doing. The parameter
/// is UTF-16, as `std::u16string` is in C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadStateWithParam {
    pub state: LoadState,
    pub param: Vec<u16>,
}

impl LoadStateWithParam {
    /// `LoadStateWithParam(LoadState state, const std::u16string& param)`.
    pub fn new(state: LoadState, param: &[u16]) -> Self {
        Self {
            state,
            param: param.to_vec(),
        }
    }
}

/// `LoadStateWithParam()`: the state is `LOAD_STATE_IDLE` and the parameter is
/// empty.
impl Default for LoadStateWithParam {
    fn default() -> Self {
        Self {
            state: LoadState::Idle,
            param: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_list() {
        assert_eq!(0, LoadState::Idle as i32);
        assert_eq!(10, LoadState::ResolvingHost as i32);
        assert_eq!(15, LoadState::ReadingResponse as i32);
    }

    #[test]
    fn default_is_idle_without_parameter() {
        let state = LoadStateWithParam::default();
        assert_eq!(LoadState::Idle, state.state);
        assert!(state.param.is_empty());
    }

    #[test]
    fn keeps_the_parameter() {
        let text: Vec<u16> = "wait".encode_utf16().collect();
        let state = LoadStateWithParam::new(LoadState::WaitingForDelegate, &text);
        assert_eq!(LoadState::WaitingForDelegate, state.state);
        assert_eq!(text, state.param);
    }
}
