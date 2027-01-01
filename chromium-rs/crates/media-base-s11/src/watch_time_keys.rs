// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/watch_time_keys.h` and `.cc`.
//!
//! The key names are the UMA names of the watch time reports. The keys that are
//! not reported to UMA convert to an empty string.

/// `WatchTimeKey`: the kinds of watch time that a media session reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WatchTimeKey {
    AudioAll = 0,
    AudioAutoPipMediaPlayback = 1,
    AudioMse = 2,
    AudioEme = 3,
    AudioSrc = 4,
    AudioHls = 5,
    AudioBattery = 6,
    AudioAc = 7,
    AudioEmbeddedExperience = 8,
    AudioNativeControlsOn = 9,
    AudioNativeControlsOff = 10,
    AudioBackgroundAll = 11,
    AudioBackgroundMse = 12,
    AudioBackgroundEme = 13,
    AudioBackgroundSrc = 14,
    AudioBackgroundHls = 15,
    AudioBackgroundBattery = 16,
    AudioBackgroundAc = 17,
    AudioBackgroundEmbeddedExperience = 18,
    AudioDisplayFullscreen = 19,
    AudioDisplayInline = 20,
    AudioDisplayPictureInPicture = 21,
    AudioVideoAll = 22,
    AudioVideoAutoPipMediaPlayback = 23,
    AudioVideoMse = 24,
    AudioVideoEme = 25,
    AudioVideoSrc = 26,
    AudioVideoHls = 27,
    AudioVideoBattery = 28,
    AudioVideoAc = 29,
    AudioVideoDisplayFullscreen = 30,
    AudioVideoDisplayInline = 31,
    AudioVideoDisplayPictureInPicture = 32,
    AudioVideoDominantVisibleContent = 33,
    AudioVideoAuxiliaryVisibleContent = 34,
    AudioVideoEmbeddedExperience = 35,
    AudioVideoNativeControlsOn = 36,
    AudioVideoNativeControlsOff = 37,
    AudioVideoBackgroundAll = 38,
    AudioVideoBackgroundMse = 39,
    AudioVideoBackgroundEme = 40,
    AudioVideoBackgroundSrc = 41,
    AudioVideoBackgroundHls = 42,
    AudioVideoBackgroundBattery = 43,
    AudioVideoBackgroundAc = 44,
    AudioVideoBackgroundEmbeddedExperience = 45,
    AudioVideoHdrAll = 46,
    AudioVideoHdrEme = 47,
    AudioVideoMutedAll = 48,
    AudioVideoMutedMse = 49,
    AudioVideoMutedEme = 50,
    AudioVideoMutedSrc = 51,
    AudioVideoMutedHls = 52,
    AudioVideoMutedBattery = 53,
    AudioVideoMutedAc = 54,
    AudioVideoMutedEmbeddedExperience = 55,
    AudioVideoMutedDisplayFullscreen = 56,
    AudioVideoMutedDisplayInline = 57,
    AudioVideoMutedDisplayPictureInPicture = 58,
    AudioVideoMutedDominantVisibleContent = 59,
    AudioVideoMutedAuxiliaryVisibleContent = 60,
    AudioVideoMutedNativeControlsOn = 61,
    AudioVideoMutedNativeControlsOff = 62,
    AudioVideoMediaFoundationAll = 63,
    AudioVideoMediaFoundationEme = 64,
    AudioVideoMediaFoundationHdrAll = 65,
    AudioVideoMediaFoundationHdrEme = 66,
    AudioVideoMediaFoundationSdrAll = 67,
    AudioVideoMediaFoundationSdrEme = 68,
    AudioVideoSdrAll = 69,
    AudioVideoSdrEme = 70,
    VideoAll = 71,
    VideoMse = 72,
    VideoEme = 73,
    VideoSrc = 74,
    VideoHls = 75,
    VideoBattery = 76,
    VideoAc = 77,
    VideoDisplayFullscreen = 78,
    VideoDisplayInline = 79,
    VideoDisplayPictureInPicture = 80,
    VideoDominantVisibleContent = 81,
    VideoAuxiliaryVisibleContent = 82,
    VideoEmbeddedExperience = 83,
    VideoNativeControlsOn = 84,
    VideoNativeControlsOff = 85,
    VideoBackgroundAll = 86,
    VideoBackgroundMse = 87,
    VideoBackgroundEme = 88,
    VideoBackgroundSrc = 89,
    VideoBackgroundHls = 90,
    VideoBackgroundBattery = 91,
    VideoBackgroundAc = 92,
    VideoBackgroundEmbeddedExperience = 93,
}

/// `kWatchTimeKeyMax`: the last key.
pub const WATCH_TIME_KEY_MAX: WatchTimeKey = WatchTimeKey::VideoBackgroundEmbeddedExperience;

/// The count of the underflow events during a media session.
pub const WATCH_TIME_UNDERFLOW_COUNT: &str = "UnderflowCount";

// UMA keys for the mean time between rebuffers, the rebuffer counts, the
// discarded watch time and the HDR watch time.
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_SRC: &str = "Media.MeanTimeBetweenRebuffers.Audio.SRC";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_MSE: &str = "Media.MeanTimeBetweenRebuffers.Audio.MSE";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_EME: &str = "Media.MeanTimeBetweenRebuffers.Audio.EME";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_HLS: &str = "Media.MeanTimeBetweenRebuffers.Audio.HLS";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_VIDEO_SRC: &str =
    "Media.MeanTimeBetweenRebuffers.AudioVideo.SRC";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_VIDEO_MSE: &str =
    "Media.MeanTimeBetweenRebuffers.AudioVideo.MSE";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_VIDEO_EME: &str =
    "Media.MeanTimeBetweenRebuffers.AudioVideo.EME";
pub const MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_VIDEO_HLS: &str =
    "Media.MeanTimeBetweenRebuffers.AudioVideo.HLS";
pub const REBUFFERS_COUNT_AUDIO_SRC: &str = "Media.RebuffersCount.Audio.SRC";
pub const REBUFFERS_COUNT_AUDIO_MSE: &str = "Media.RebuffersCount.Audio.MSE";
pub const REBUFFERS_COUNT_AUDIO_EME: &str = "Media.RebuffersCount.Audio.EME";
pub const REBUFFERS_COUNT_AUDIO_HLS: &str = "Media.RebuffersCount.Audio.HLS";
pub const REBUFFERS_COUNT_AUDIO_VIDEO_SRC: &str = "Media.RebuffersCount.AudioVideo.SRC";
pub const REBUFFERS_COUNT_AUDIO_VIDEO_MSE: &str = "Media.RebuffersCount.AudioVideo.MSE";
pub const REBUFFERS_COUNT_AUDIO_VIDEO_EME: &str = "Media.RebuffersCount.AudioVideo.EME";
pub const REBUFFERS_COUNT_AUDIO_VIDEO_HLS: &str = "Media.RebuffersCount.AudioVideo.HLS";
pub const DISCARDED_WATCH_TIME_AUDIO_SRC: &str = "Media.WatchTime.Audio.Discarded.SRC";
pub const DISCARDED_WATCH_TIME_AUDIO_MSE: &str = "Media.WatchTime.Audio.Discarded.MSE";
pub const DISCARDED_WATCH_TIME_AUDIO_EME: &str = "Media.WatchTime.Audio.Discarded.EME";
pub const DISCARDED_WATCH_TIME_AUDIO_HLS: &str = "Media.WatchTime.Audio.Discarded.HLS";
pub const DISCARDED_WATCH_TIME_AUDIO_VIDEO_SRC: &str = "Media.WatchTime.AudioVideo.Discarded.SRC";
pub const DISCARDED_WATCH_TIME_AUDIO_VIDEO_MSE: &str = "Media.WatchTime.AudioVideo.Discarded.MSE";
pub const DISCARDED_WATCH_TIME_AUDIO_VIDEO_EME: &str = "Media.WatchTime.AudioVideo.Discarded.EME";
pub const DISCARDED_WATCH_TIME_AUDIO_VIDEO_HLS: &str = "Media.WatchTime.AudioVideo.Discarded.HLS";
pub const WATCH_TIME_AUDIO_VIDEO_HDR_ALL: &str = "Media.WatchTime.AudioVideo.HDR.All";
pub const WATCH_TIME_AUDIO_VIDEO_HDR_EME: &str = "Media.WatchTime.AudioVideo.HDR.EME";
pub const WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_HDR_ALL: &str =
    "Media.WatchTime.AudioVideo.MediaFoundation.HDR.All";
pub const WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_HDR_EME: &str =
    "Media.WatchTime.AudioVideo.MediaFoundation.HDR.EME";

// Audio and video watch time metrics, as sent to UMA.
const WATCH_TIME_AUDIO_VIDEO_ALL: &str = "Media.WatchTime.AudioVideo.All";
const WATCH_TIME_AUDIO_VIDEO_MSE: &str = "Media.WatchTime.AudioVideo.MSE";
const WATCH_TIME_AUDIO_VIDEO_EME: &str = "Media.WatchTime.AudioVideo.EME";
const WATCH_TIME_AUDIO_VIDEO_SRC: &str = "Media.WatchTime.AudioVideo.SRC";
const WATCH_TIME_AUDIO_VIDEO_HLS: &str = "Media.WatchTime.AudioVideo.HLS";
const WATCH_TIME_AUDIO_VIDEO_BATTERY: &str = "Media.WatchTime.AudioVideo.Battery";
const WATCH_TIME_AUDIO_VIDEO_AC: &str = "Media.WatchTime.AudioVideo.AC";
const WATCH_TIME_AUDIO_VIDEO_DISPLAY_FULLSCREEN: &str =
    "Media.WatchTime.AudioVideo.DisplayFullscreen";
const WATCH_TIME_AUDIO_VIDEO_DISPLAY_INLINE: &str = "Media.WatchTime.AudioVideo.DisplayInline";
const WATCH_TIME_AUDIO_VIDEO_DISPLAY_PICTURE_IN_PICTURE: &str =
    "Media.WatchTime.AudioVideo.DisplayPictureInPicture";
const WATCH_TIME_AUDIO_VIDEO_DOMINANT_VISIBLE_CONTENT: &str =
    "Media.WatchTime.AudioVideo.DominantVisibleContent";
const WATCH_TIME_AUDIO_VIDEO_AUXILIARY_VISIBLE_CONTENT: &str =
    "Media.WatchTime.AudioVideo.AuxiliaryVisibleContent";
const WATCH_TIME_AUDIO_VIDEO_EMBEDDED_EXPERIENCE: &str =
    "Media.WatchTime.AudioVideo.EmbeddedExperience";
const WATCH_TIME_AUDIO_VIDEO_NATIVE_CONTROLS_ON: &str =
    "Media.WatchTime.AudioVideo.NativeControlsOn";
const WATCH_TIME_AUDIO_VIDEO_NATIVE_CONTROLS_OFF: &str =
    "Media.WatchTime.AudioVideo.NativeControlsOff";
const WATCH_TIME_AUDIO_ALL: &str = "Media.WatchTime.Audio.All";
const WATCH_TIME_AUDIO_MSE: &str = "Media.WatchTime.Audio.MSE";
const WATCH_TIME_AUDIO_EME: &str = "Media.WatchTime.Audio.EME";
const WATCH_TIME_AUDIO_SRC: &str = "Media.WatchTime.Audio.SRC";
const WATCH_TIME_AUDIO_HLS: &str = "Media.WatchTime.Audio.HLS";
const WATCH_TIME_AUDIO_BATTERY: &str = "Media.WatchTime.Audio.Battery";
const WATCH_TIME_AUDIO_AC: &str = "Media.WatchTime.Audio.AC";
const WATCH_TIME_AUDIO_EMBEDDED_EXPERIENCE: &str = "Media.WatchTime.Audio.EmbeddedExperience";
const WATCH_TIME_AUDIO_NATIVE_CONTROLS_ON: &str = "Media.WatchTime.Audio.NativeControlsOn";
const WATCH_TIME_AUDIO_NATIVE_CONTROLS_OFF: &str = "Media.WatchTime.Audio.NativeControlsOff";
const WATCH_TIME_AUDIO_BACKGROUND_ALL: &str = "Media.WatchTime.Audio.Background.All";
const WATCH_TIME_AUDIO_BACKGROUND_MSE: &str = "Media.WatchTime.Audio.Background.MSE";
const WATCH_TIME_AUDIO_BACKGROUND_EME: &str = "Media.WatchTime.Audio.Background.EME";
const WATCH_TIME_AUDIO_BACKGROUND_SRC: &str = "Media.WatchTime.Audio.Background.SRC";
const WATCH_TIME_AUDIO_BACKGROUND_HLS: &str = "Media.WatchTime.Audio.Background.HLS";
const WATCH_TIME_AUDIO_BACKGROUND_BATTERY: &str = "Media.WatchTime.Audio.Background.Battery";
const WATCH_TIME_AUDIO_BACKGROUND_AC: &str = "Media.WatchTime.Audio.Background.AC";
const WATCH_TIME_AUDIO_BACKGROUND_EMBEDDED_EXPERIENCE: &str =
    "Media.WatchTime.Audio.Background.EmbeddedExperience";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_ALL: &str = "Media.WatchTime.AudioVideo.Background.All";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_MSE: &str = "Media.WatchTime.AudioVideo.Background.MSE";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_EME: &str = "Media.WatchTime.AudioVideo.Background.EME";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_SRC: &str = "Media.WatchTime.AudioVideo.Background.SRC";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_HLS: &str = "Media.WatchTime.AudioVideo.Background.HLS";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_BATTERY: &str =
    "Media.WatchTime.AudioVideo.Background.Battery";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_AC: &str = "Media.WatchTime.AudioVideo.Background.AC";
const WATCH_TIME_AUDIO_VIDEO_BACKGROUND_EMBEDDED_EXPERIENCE: &str =
    "Media.WatchTime.AudioVideo.Background.EmbeddedExperience";
const WATCH_TIME_AUDIO_VIDEO_MUTED_ALL: &str = "Media.WatchTime.AudioVideo.Muted.All";
const WATCH_TIME_AUDIO_VIDEO_MUTED_MSE: &str = "Media.WatchTime.AudioVideo.Muted.MSE";
const WATCH_TIME_AUDIO_VIDEO_MUTED_EME: &str = "Media.WatchTime.AudioVideo.Muted.EME";
const WATCH_TIME_AUDIO_VIDEO_MUTED_SRC: &str = "Media.WatchTime.AudioVideo.Muted.SRC";
const WATCH_TIME_AUDIO_VIDEO_MUTED_HLS: &str = "Media.WatchTime.AudioVideo.Muted.HLS";
const WATCH_TIME_AUDIO_VIDEO_MUTED_DOMINANT_VISIBLE_CONTENT: &str =
    "Media.WatchTime.AudioVideo.Muted.DominantVisibleContent";
const WATCH_TIME_AUDIO_VIDEO_MUTED_AUXILIARY_VISIBLE_CONTENT: &str =
    "Media.WatchTime.AudioVideo.Muted.AuxiliaryVisibleContent";
const WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_ALL: &str =
    "Media.WatchTime.AudioVideo.MediaFoundation.All";
const WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_EME: &str =
    "Media.WatchTime.AudioVideo.MediaFoundation.Eme";
const WATCH_TIME_AUDIO_VIDEO_AUTO_PIP_MEDIA_PLAYBACK: &str =
    "Media.WatchTime.AudioVideo.AutoPipMediaPlayback";
const WATCH_TIME_AUDIO_AUTO_PIP_MEDIA_PLAYBACK: &str = "Media.WatchTime.Audio.AutoPipMediaPlayback";

/// `ConvertWatchTimeKeyToStringForUma`: the UMA name of a key, or an empty
/// string if the key is not logged to UMA.
pub fn convert_watch_time_key_to_string_for_uma(key: WatchTimeKey) -> &'static str {
    match key {
        WatchTimeKey::AudioAll => WATCH_TIME_AUDIO_ALL,
        WatchTimeKey::AudioAutoPipMediaPlayback => WATCH_TIME_AUDIO_AUTO_PIP_MEDIA_PLAYBACK,
        WatchTimeKey::AudioMse => WATCH_TIME_AUDIO_MSE,
        WatchTimeKey::AudioEme => WATCH_TIME_AUDIO_EME,
        WatchTimeKey::AudioSrc => WATCH_TIME_AUDIO_SRC,
        WatchTimeKey::AudioHls => WATCH_TIME_AUDIO_HLS,
        WatchTimeKey::AudioBattery => WATCH_TIME_AUDIO_BATTERY,
        WatchTimeKey::AudioAc => WATCH_TIME_AUDIO_AC,
        WatchTimeKey::AudioEmbeddedExperience => WATCH_TIME_AUDIO_EMBEDDED_EXPERIENCE,
        WatchTimeKey::AudioNativeControlsOn => WATCH_TIME_AUDIO_NATIVE_CONTROLS_ON,
        WatchTimeKey::AudioNativeControlsOff => WATCH_TIME_AUDIO_NATIVE_CONTROLS_OFF,
        WatchTimeKey::AudioBackgroundAll => WATCH_TIME_AUDIO_BACKGROUND_ALL,
        WatchTimeKey::AudioBackgroundMse => WATCH_TIME_AUDIO_BACKGROUND_MSE,
        WatchTimeKey::AudioBackgroundEme => WATCH_TIME_AUDIO_BACKGROUND_EME,
        WatchTimeKey::AudioBackgroundSrc => WATCH_TIME_AUDIO_BACKGROUND_SRC,
        WatchTimeKey::AudioBackgroundHls => WATCH_TIME_AUDIO_BACKGROUND_HLS,
        WatchTimeKey::AudioBackgroundBattery => WATCH_TIME_AUDIO_BACKGROUND_BATTERY,
        WatchTimeKey::AudioBackgroundAc => WATCH_TIME_AUDIO_BACKGROUND_AC,
        WatchTimeKey::AudioBackgroundEmbeddedExperience => {
            WATCH_TIME_AUDIO_BACKGROUND_EMBEDDED_EXPERIENCE
        }
        WatchTimeKey::AudioVideoAll => WATCH_TIME_AUDIO_VIDEO_ALL,
        WatchTimeKey::AudioVideoAutoPipMediaPlayback => {
            WATCH_TIME_AUDIO_VIDEO_AUTO_PIP_MEDIA_PLAYBACK
        }
        WatchTimeKey::AudioVideoMse => WATCH_TIME_AUDIO_VIDEO_MSE,
        WatchTimeKey::AudioVideoEme => WATCH_TIME_AUDIO_VIDEO_EME,
        WatchTimeKey::AudioVideoSrc => WATCH_TIME_AUDIO_VIDEO_SRC,
        WatchTimeKey::AudioVideoHls => WATCH_TIME_AUDIO_VIDEO_HLS,
        WatchTimeKey::AudioVideoBattery => WATCH_TIME_AUDIO_VIDEO_BATTERY,
        WatchTimeKey::AudioVideoAc => WATCH_TIME_AUDIO_VIDEO_AC,
        WatchTimeKey::AudioVideoDisplayFullscreen => WATCH_TIME_AUDIO_VIDEO_DISPLAY_FULLSCREEN,
        WatchTimeKey::AudioVideoDisplayInline => WATCH_TIME_AUDIO_VIDEO_DISPLAY_INLINE,
        WatchTimeKey::AudioVideoDisplayPictureInPicture => {
            WATCH_TIME_AUDIO_VIDEO_DISPLAY_PICTURE_IN_PICTURE
        }
        WatchTimeKey::AudioVideoDominantVisibleContent => {
            WATCH_TIME_AUDIO_VIDEO_DOMINANT_VISIBLE_CONTENT
        }
        WatchTimeKey::AudioVideoAuxiliaryVisibleContent => {
            WATCH_TIME_AUDIO_VIDEO_AUXILIARY_VISIBLE_CONTENT
        }
        WatchTimeKey::AudioVideoEmbeddedExperience => WATCH_TIME_AUDIO_VIDEO_EMBEDDED_EXPERIENCE,
        WatchTimeKey::AudioVideoNativeControlsOn => WATCH_TIME_AUDIO_VIDEO_NATIVE_CONTROLS_ON,
        WatchTimeKey::AudioVideoNativeControlsOff => WATCH_TIME_AUDIO_VIDEO_NATIVE_CONTROLS_OFF,
        WatchTimeKey::AudioVideoBackgroundAll => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_ALL,
        WatchTimeKey::AudioVideoBackgroundMse => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_MSE,
        WatchTimeKey::AudioVideoBackgroundEme => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_EME,
        WatchTimeKey::AudioVideoBackgroundSrc => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_SRC,
        WatchTimeKey::AudioVideoBackgroundHls => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_HLS,
        WatchTimeKey::AudioVideoBackgroundBattery => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_BATTERY,
        WatchTimeKey::AudioVideoBackgroundAc => WATCH_TIME_AUDIO_VIDEO_BACKGROUND_AC,
        WatchTimeKey::AudioVideoBackgroundEmbeddedExperience => {
            WATCH_TIME_AUDIO_VIDEO_BACKGROUND_EMBEDDED_EXPERIENCE
        }
        WatchTimeKey::AudioVideoHdrAll => WATCH_TIME_AUDIO_VIDEO_HDR_ALL,
        WatchTimeKey::AudioVideoHdrEme => WATCH_TIME_AUDIO_VIDEO_HDR_EME,
        WatchTimeKey::AudioVideoMutedAll => WATCH_TIME_AUDIO_VIDEO_MUTED_ALL,
        WatchTimeKey::AudioVideoMutedMse => WATCH_TIME_AUDIO_VIDEO_MUTED_MSE,
        WatchTimeKey::AudioVideoMutedEme => WATCH_TIME_AUDIO_VIDEO_MUTED_EME,
        WatchTimeKey::AudioVideoMutedSrc => WATCH_TIME_AUDIO_VIDEO_MUTED_SRC,
        WatchTimeKey::AudioVideoMutedHls => WATCH_TIME_AUDIO_VIDEO_MUTED_HLS,
        WatchTimeKey::AudioVideoMutedDominantVisibleContent => {
            WATCH_TIME_AUDIO_VIDEO_MUTED_DOMINANT_VISIBLE_CONTENT
        }
        WatchTimeKey::AudioVideoMutedAuxiliaryVisibleContent => {
            WATCH_TIME_AUDIO_VIDEO_MUTED_AUXILIARY_VISIBLE_CONTENT
        }
        WatchTimeKey::AudioVideoMediaFoundationAll => WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_ALL,
        WatchTimeKey::AudioVideoMediaFoundationHdrAll => {
            WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_HDR_ALL
        }
        WatchTimeKey::AudioVideoMediaFoundationHdrEme => {
            WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_HDR_EME
        }
        WatchTimeKey::AudioVideoMediaFoundationEme => WATCH_TIME_AUDIO_VIDEO_MEDIA_FOUNDATION_EME,
        WatchTimeKey::AudioDisplayFullscreen => "",
        WatchTimeKey::AudioDisplayInline => "",
        WatchTimeKey::AudioDisplayPictureInPicture => "",
        WatchTimeKey::AudioVideoSdrAll => "",
        WatchTimeKey::AudioVideoSdrEme => "",
        WatchTimeKey::AudioVideoMediaFoundationSdrAll => "",
        WatchTimeKey::AudioVideoMediaFoundationSdrEme => "",
        WatchTimeKey::AudioVideoMutedBattery => "",
        WatchTimeKey::AudioVideoMutedAc => "",
        WatchTimeKey::AudioVideoMutedEmbeddedExperience => "",
        WatchTimeKey::AudioVideoMutedDisplayFullscreen => "",
        WatchTimeKey::AudioVideoMutedDisplayInline => "",
        WatchTimeKey::AudioVideoMutedDisplayPictureInPicture => "",
        WatchTimeKey::AudioVideoMutedNativeControlsOn => "",
        WatchTimeKey::AudioVideoMutedNativeControlsOff => "",
        WatchTimeKey::VideoAll => "",
        WatchTimeKey::VideoMse => "",
        WatchTimeKey::VideoEme => "",
        WatchTimeKey::VideoSrc => "",
        WatchTimeKey::VideoHls => "",
        WatchTimeKey::VideoBattery => "",
        WatchTimeKey::VideoAc => "",
        WatchTimeKey::VideoDisplayFullscreen => "",
        WatchTimeKey::VideoDisplayInline => "",
        WatchTimeKey::VideoDisplayPictureInPicture => "",
        WatchTimeKey::VideoDominantVisibleContent => "",
        WatchTimeKey::VideoAuxiliaryVisibleContent => "",
        WatchTimeKey::VideoEmbeddedExperience => "",
        WatchTimeKey::VideoNativeControlsOn => "",
        WatchTimeKey::VideoNativeControlsOff => "",
        WatchTimeKey::VideoBackgroundAll => "",
        WatchTimeKey::VideoBackgroundMse => "",
        WatchTimeKey::VideoBackgroundEme => "",
        WatchTimeKey::VideoBackgroundSrc => "",
        WatchTimeKey::VideoBackgroundHls => "",
        WatchTimeKey::VideoBackgroundBattery => "",
        WatchTimeKey::VideoBackgroundAc => "",
        WatchTimeKey::VideoBackgroundEmbeddedExperience => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enum_has_the_cpp_entries_in_order() {
        assert_eq!(WATCH_TIME_KEY_MAX as i32, 93);
        assert_eq!(WatchTimeKey::AudioAll as i32, 0);
        assert_eq!(WatchTimeKey::AudioVideoAll as i32, 22);
        assert_eq!(WatchTimeKey::AudioVideoMutedAll as i32, 48);
        assert_eq!(WatchTimeKey::VideoAll as i32, 71);
        assert_eq!(WatchTimeKey::VideoBackgroundEmbeddedExperience as i32, 93);
    }

    #[test]
    fn first_last_and_middle_names_match_the_cpp() {
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::AudioAll),
            "Media.WatchTime.Audio.All"
        );
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::AudioVideoAutoPipMediaPlayback),
            "Media.WatchTime.AudioVideo.AutoPipMediaPlayback"
        );
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::AudioVideoMutedAll),
            "Media.WatchTime.AudioVideo.Muted.All"
        );
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::AudioVideoMediaFoundationEme),
            "Media.WatchTime.AudioVideo.MediaFoundation.Eme"
        );
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::AudioVideoMediaFoundationHdrAll),
            "Media.WatchTime.AudioVideo.MediaFoundation.HDR.All"
        );
        assert_eq!(
            convert_watch_time_key_to_string_for_uma(WatchTimeKey::VideoAll),
            ""
        );
    }

    #[test]
    fn keys_that_are_not_reported_convert_to_empty() {
        for key in [
            WatchTimeKey::AudioDisplayFullscreen,
            WatchTimeKey::AudioVideoSdrAll,
            WatchTimeKey::AudioVideoMutedBattery,
            WatchTimeKey::VideoBackgroundEmbeddedExperience,
        ] {
            assert_eq!(convert_watch_time_key_to_string_for_uma(key), "");
        }
    }

    #[test]
    fn constants_have_the_cpp_values() {
        assert_eq!(WATCH_TIME_UNDERFLOW_COUNT, "UnderflowCount");
        assert_eq!(
            MEAN_TIME_BETWEEN_REBUFFERS_AUDIO_SRC,
            "Media.MeanTimeBetweenRebuffers.Audio.SRC"
        );
        assert_eq!(
            REBUFFERS_COUNT_AUDIO_VIDEO_HLS,
            "Media.RebuffersCount.AudioVideo.HLS"
        );
        assert_eq!(
            DISCARDED_WATCH_TIME_AUDIO_EME,
            "Media.WatchTime.Audio.Discarded.EME"
        );
        assert_eq!(
            WATCH_TIME_AUDIO_VIDEO_HDR_EME,
            "Media.WatchTime.AudioVideo.HDR.EME"
        );
    }
}
