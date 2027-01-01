// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/vr/model/capturing_state_model.h`.

/// `CapturingStateModel`: which permissions are granted or in use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CapturingStateModel {
    pub audio_capture_enabled: bool,
    pub video_capture_enabled: bool,
    pub screen_capture_enabled: bool,
    pub location_access_enabled: bool,
    pub bluetooth_connected: bool,
    pub usb_connected: bool,
    pub midi_connected: bool,
}

/// `CapturingStateModelMemberPtr`: a pointer to one of the flags, as a
/// function that reads it.
pub type CapturingStateModelMemberPtr = fn(&CapturingStateModel) -> bool;

impl CapturingStateModel {
    /// `IsAtleastOnePermissionGrantedOrInUse()`.
    pub fn is_atleast_one_permission_granted_or_in_use(&self) -> bool {
        self.audio_capture_enabled
            || self.video_capture_enabled
            || self.screen_capture_enabled
            || self.location_access_enabled
            || self.bluetooth_connected
            || self.usb_connected
            || self.midi_connected
    }

    /// `NewlyUpdatedPermissions()`: a model with only those flags set that
    /// were false in `old` and are true in `self`.
    pub fn newly_updated_permissions(&self, old: &CapturingStateModel) -> CapturingStateModel {
        CapturingStateModel {
            audio_capture_enabled: !old.audio_capture_enabled && self.audio_capture_enabled,
            video_capture_enabled: !old.video_capture_enabled && self.video_capture_enabled,
            screen_capture_enabled: !old.screen_capture_enabled && self.screen_capture_enabled,
            location_access_enabled: !old.location_access_enabled && self.location_access_enabled,
            bluetooth_connected: !old.bluetooth_connected && self.bluetooth_connected,
            usb_connected: !old.usb_connected && self.usb_connected,
            midi_connected: !old.midi_connected && self.midi_connected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newly_updated_permissions_keeps_only_new_flags() {
        let old = CapturingStateModel {
            audio_capture_enabled: true,
            usb_connected: true,
            ..CapturingStateModel::default()
        };
        let new = CapturingStateModel {
            audio_capture_enabled: true,
            video_capture_enabled: true,
            midi_connected: true,
            usb_connected: false,
            ..CapturingStateModel::default()
        };
        let newly = new.newly_updated_permissions(&old);
        assert_eq!(
            newly,
            CapturingStateModel {
                video_capture_enabled: true,
                midi_connected: true,
                ..CapturingStateModel::default()
            }
        );
        assert!(newly.is_atleast_one_permission_granted_or_in_use());
        assert!(!CapturingStateModel::default().is_atleast_one_permission_granted_or_in_use());
    }

    #[test]
    fn member_pointer_reads_a_flag() {
        let read: CapturingStateModelMemberPtr = |model| model.bluetooth_connected;
        let model = CapturingStateModel {
            bluetooth_connected: true,
            ..CapturingStateModel::default()
        };
        assert!(read(&model));
    }
}
