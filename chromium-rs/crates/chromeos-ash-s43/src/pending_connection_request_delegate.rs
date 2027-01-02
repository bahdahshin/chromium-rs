// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/pending_connection_request_delegate.{h,cc}`.

use std::fmt;

use chromium_base::token::UnguessableToken;

/// `PendingConnectionRequestDelegate::FailedConnectionReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailedConnectionReason {
    /// The requester canceled the attempt before it resulted in a connection.
    RequestCanceledByClient,
    /// The request could not be completed because a connection could not be
    /// established, such as a timeout finding the remote device.
    RequestFailed,
}

/// `operator<<` for `FailedConnectionReason`.
impl fmt::Display for FailedConnectionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::RequestCanceledByClient => "[request canceled by client]",
            Self::RequestFailed => "[request failed]",
        })
    }
}

/// `PendingConnectionRequestDelegate`.
pub trait PendingConnectionRequestDelegate {
    /// Called when a pending connection request fails to establish a
    /// connection. `request_id` is the ID that the request returned.
    fn on_request_finished_without_connection(
        &self,
        request_id: &UnguessableToken,
        reason: FailedConnectionReason,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_strings() {
        assert_eq!(
            "[request canceled by client]",
            FailedConnectionReason::RequestCanceledByClient.to_string()
        );
        assert_eq!(
            "[request failed]",
            FailedConnectionReason::RequestFailed.to_string()
        );
    }
}
