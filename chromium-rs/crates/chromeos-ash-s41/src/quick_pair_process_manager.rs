// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/quick_pair/quick_pair_process_manager.h` and
//! `.cc`.
//!
//! The `FastPairDataParser` remote that a reference gives out is an associated
//! type of [`ProcessReference`].

use std::fmt;

/// `QuickPairProcessManager::ShutdownReason`. The numbers are the values of the
/// C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownReason {
    /// `kNormal`.
    Normal = 0,
    /// `kCrash`.
    Crash = 1,
    /// `kFastPairDataParserMojoPipeDisconnection`. Also `kMaxValue`.
    FastPairDataParserMojoPipeDisconnection = 2,
}

impl fmt::Display for ShutdownReason {
    /// `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ShutdownReason::Normal => "[Normal]",
            ShutdownReason::Crash => "[Crash]",
            ShutdownReason::FastPairDataParserMojoPipeDisconnection => {
                "[FastPairDataParser Mojo Pipe Disconnection]"
            }
        };
        f.write_str(text)
    }
}

/// `QuickPairProcessManager::ProcessReference`.
pub trait ProcessReference {
    /// `mojo::SharedRemote<mojom::FastPairDataParser>`.
    type FastPairDataParser;

    /// `GetFastPairDataParser`.
    fn get_fast_pair_data_parser(&self) -> &Self::FastPairDataParser;
}

/// `QuickPairProcessManager`.
pub trait QuickPairProcessManager {
    /// The reference that [`Self::get_process_reference`] gives out.
    type Reference: ProcessReference;

    /// `GetProcessReference`. `on_process_stopped_callback` is invoked with the
    /// reason when the process stops.
    fn get_process_reference(
        &self,
        on_process_stopped_callback: Box<dyn FnOnce(ShutdownReason)>,
    ) -> Box<Self::Reference>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_reasons_have_their_numbers_and_text() {
        assert_eq!(ShutdownReason::Normal as i32, 0);
        assert_eq!(ShutdownReason::Crash as i32, 1);
        assert_eq!(
            ShutdownReason::FastPairDataParserMojoPipeDisconnection as i32,
            2
        );
        assert_eq!(ShutdownReason::Normal.to_string(), "[Normal]");
        assert_eq!(ShutdownReason::Crash.to_string(), "[Crash]");
        assert_eq!(
            ShutdownReason::FastPairDataParserMojoPipeDisconnection.to_string(),
            "[FastPairDataParser Mojo Pipe Disconnection]"
        );
    }
}
