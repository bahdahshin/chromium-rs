// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/media_session/public/cpp/util.h` and `.cc`.

use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::Remote;
use chromium_mojom::services::media_session::public::mojom::constants::kDefaultSeekTimeSeconds;
use chromium_mojom::services::media_session::public::mojom::media_controller::MediaController;
use chromium_mojom::services::media_session::public::mojom::media_session::MediaSessionAction;

/// `kDefaultSeekTime`: `base::Seconds(kDefaultSeekTimeSeconds)`.
const DEFAULT_SEEK_TIME: TimeDelta = TimeDelta::from_secs(kDefaultSeekTimeSeconds as i64);

/// `media_session::PerformMediaSessionAction()`. Actions that the controller
/// does not have a call for do nothing.
pub fn perform_media_session_action(
    action: MediaSessionAction,
    media_controller_remote: &Remote<dyn MediaController>,
) {
    match action {
        MediaSessionAction::kPreviousTrack => {
            media_controller_remote.call(|controller| controller.previous_track());
        }
        MediaSessionAction::kSeekBackward => {
            let seek_time = -DEFAULT_SEEK_TIME;
            media_controller_remote.call(move |controller| controller.seek(seek_time));
        }
        MediaSessionAction::kPlay => {
            media_controller_remote.call(|controller| controller.resume());
        }
        MediaSessionAction::kPause => {
            media_controller_remote.call(|controller| controller.suspend());
        }
        MediaSessionAction::kSeekForward => {
            media_controller_remote.call(|controller| controller.seek(DEFAULT_SEEK_TIME));
        }
        MediaSessionAction::kNextTrack => {
            media_controller_remote.call(|controller| controller.next_track());
        }
        MediaSessionAction::kStop => {
            media_controller_remote.call(|controller| controller.stop());
        }
        MediaSessionAction::kEnterPictureInPicture => {
            media_controller_remote.call(|controller| controller.enter_picture_in_picture());
        }
        MediaSessionAction::kExitPictureInPicture => {
            media_controller_remote.call(|controller| controller.exit_picture_in_picture());
        }
        MediaSessionAction::kToggleMicrophone => {
            media_controller_remote.call(|controller| controller.toggle_microphone());
        }
        MediaSessionAction::kToggleCamera => {
            media_controller_remote.call(|controller| controller.toggle_camera());
        }
        MediaSessionAction::kHangUp => {
            media_controller_remote.call(|controller| controller.hang_up());
        }
        MediaSessionAction::kRaise => {
            media_controller_remote.call(|controller| controller.raise());
        }
        MediaSessionAction::kEnterAutoPictureInPicture => {
            media_controller_remote.call(|controller| controller.enter_auto_picture_in_picture());
        }
        MediaSessionAction::kSaveVideoFrame => {
            media_controller_remote.call(|controller| controller.save_video_frame());
        }
        MediaSessionAction::kSkipAd => {
            media_controller_remote.call(|controller| controller.skip_ad());
        }
        MediaSessionAction::kSetMute
        | MediaSessionAction::kSeekTo
        | MediaSessionAction::kScrubTo
        | MediaSessionAction::kSwitchAudioDevice
        | MediaSessionAction::kPreviousSlide
        | MediaSessionAction::kNextSlide => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_time_is_the_default_number_of_seconds() {
        assert_eq!(DEFAULT_SEEK_TIME, TimeDelta::from_secs(5));
    }
}
