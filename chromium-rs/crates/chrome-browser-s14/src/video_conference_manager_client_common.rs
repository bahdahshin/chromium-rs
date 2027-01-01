// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/video_conference/video_conference_manager_client_common.{h,cc}`.

use chromium_base::time::Time;
use chromium_base::token::UnguessableToken;

/// `kIdsToSkipForVideoConference`: the extension ids that are never shown as
/// video conference clients, and the `feedback` page of the Feedback tool.
pub const IDS_TO_SKIP_FOR_VIDEO_CONFERENCE: [&[u8]; 3] = [
    // TestExtensionID
    b"behllobkkfkfnphdnhnkndlbkcpglgmj",
    // SigninProfileTestExtensionID
    b"mecfefiddjlmabpeilblgegnbioikfmp",
    // Chrome Feedback tool chrome://feedback/.
    b"feedback",
];

/// `ShouldSkipIdForVideoConference`: true if `id` is one of
/// `IDS_TO_SKIP_FOR_VIDEO_CONFERENCE`, compared byte for byte.
pub fn should_skip_id_for_video_conference(id: &[u8]) -> bool {
    IDS_TO_SKIP_FOR_VIDEO_CONFERENCE.contains(&id)
}

/// `VideoConferencePermissions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoConferencePermissions {
    pub has_camera_permission: bool,
    pub has_microphone_permission: bool,
}

/// `VideoConferenceWebAppState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoConferenceWebAppState {
    pub id: UnguessableToken,
    pub last_activity_time: Time,
    pub is_capturing_microphone: bool,
    pub is_capturing_camera: bool,
    pub is_capturing_screen: bool,
    pub is_extension: bool,
}

/// `VideoConferenceMediaType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoConferenceMediaType {
    Camera,
    Microphone,
    Screen,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_the_listed_ids() {
        assert!(should_skip_id_for_video_conference(
            b"behllobkkfkfnphdnhnkndlbkcpglgmj"
        ));
        assert!(should_skip_id_for_video_conference(
            b"mecfefiddjlmabpeilblgegnbioikfmp"
        ));
        assert!(should_skip_id_for_video_conference(b"feedback"));
    }

    #[test]
    fn does_not_skip_other_ids() {
        assert!(!should_skip_id_for_video_conference(b""));
        assert!(!should_skip_id_for_video_conference(b"Feedback"));
        assert!(!should_skip_id_for_video_conference(b"feedback "));
        assert!(!should_skip_id_for_video_conference(
            b"abcdefghijklmnopabcdefghijklmnop"
        ));
    }

    #[test]
    fn permissions_default_to_false() {
        let permissions = VideoConferencePermissions::default();
        assert!(!permissions.has_camera_permission);
        assert!(!permissions.has_microphone_permission);
    }
}
