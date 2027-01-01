// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The enums and the struct of `media/midi/midi_service.mojom` that the MIDI
//! manager uses. `chromium-mojom` has no `midi` module, so they are written
//! here, with the values and the order of the mojom file. The first value of
//! each enum is its default, as in Mojo.

/// `midi.mojom.Result`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Result {
    #[default]
    NotInitialized,
    Ok,
    NotSupported,
    InitializationError,
}

/// `midi.mojom.PortState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PortState {
    #[default]
    Disconnected,
    Connected,
    Opened,
}

/// `midi.mojom.PortInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortInfo {
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    pub version: String,
    pub state: PortState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_first_values() {
        assert_eq!(Result::default(), Result::NotInitialized);
        assert_eq!(PortState::default(), PortState::Disconnected);
        assert_eq!(PortInfo::default().state, PortState::Disconnected);
    }
}
