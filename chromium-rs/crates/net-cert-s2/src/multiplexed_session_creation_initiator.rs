// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/spdy/multiplexed_session_creation_initiator.h`.

/// What started the creation of a multiplexed session,
/// `MultiplexedSessionCreationInitiator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MultiplexedSessionCreationInitiator {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kPreconnect`.
    Preconnect = 1,
}

impl MultiplexedSessionCreationInitiator {
    /// `kMaxValue`, the largest value of the enum.
    pub const MAX_VALUE: MultiplexedSessionCreationInitiator =
        MultiplexedSessionCreationInitiator::Preconnect;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(MultiplexedSessionCreationInitiator::Unknown as i32, 0);
        assert_eq!(
            MultiplexedSessionCreationInitiator::MAX_VALUE,
            MultiplexedSessionCreationInitiator::Preconnect
        );
    }
}
