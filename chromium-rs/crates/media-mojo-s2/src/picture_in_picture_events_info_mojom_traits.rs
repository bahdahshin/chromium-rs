// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/picture_in_picture_events_info_mojom_traits.h`
//! and `.cc`.
//!
//! The C++ traits convert `media::PictureInPictureEventsInfo::AutoPipInfo` and
//! its `AutoPipReason` to and from the mojom types of
//! `picture_in_picture_events_info.mojom`. The generated enum `AutoPipReason`
//! is in `chromium-mojom`. The wire encoding of mojo is not ported.

use chromium_mojom::media::mojo::mojom::media_types::AutoPipReason as MojomAutoPipReason;
use media_base_s4::picture_in_picture_events_info::{AutoPipInfo, AutoPipReason};

/// The data view of `media.mojom.AutoPipInfo`.
pub mod mojom {
    use super::*;

    /// `media.mojom.AutoPipInfo`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AutoPipInfoDataView {
        pub auto_pip_reason: MojomAutoPipReason,
        pub has_audio_focus: bool,
        pub is_playing: bool,
        pub was_recently_audible: bool,
        pub has_safe_url: bool,
        pub meets_media_engagement_conditions: bool,
        pub blocked_due_to_content_setting: bool,
    }
}

use mojom::AutoPipInfoDataView;

/// `EnumTraits<media::mojom::AutoPipReason, PictureInPictureEventsInfo::AutoPipReason>`.
pub struct AutoPipReasonEnumTraits;

impl AutoPipReasonEnumTraits {
    /// `ToMojom`: the mojom value of a reason.
    pub fn to_mojom(input: AutoPipReason) -> MojomAutoPipReason {
        match input {
            AutoPipReason::Unknown => MojomAutoPipReason::kUnknown,
            AutoPipReason::VideoConferencing => MojomAutoPipReason::kVideoConferencing,
            AutoPipReason::MediaPlayback => MojomAutoPipReason::kMediaPlayback,
            AutoPipReason::BrowserInitiated => MojomAutoPipReason::kBrowserInitiated,
        }
    }

    /// `FromMojom`: the reason of a mojom value. Every value has one.
    pub fn from_mojom(input: MojomAutoPipReason) -> AutoPipReason {
        match input {
            MojomAutoPipReason::kUnknown => AutoPipReason::Unknown,
            MojomAutoPipReason::kVideoConferencing => AutoPipReason::VideoConferencing,
            MojomAutoPipReason::kMediaPlayback => AutoPipReason::MediaPlayback,
            MojomAutoPipReason::kBrowserInitiated => AutoPipReason::BrowserInitiated,
        }
    }
}

/// `StructTraits<media::mojom::AutoPipInfoDataView, AutoPipInfo>`.
pub struct AutoPipInfoStructTraits;

impl AutoPipInfoStructTraits {
    /// The reason that the picture-in-picture window opened automatically.
    pub fn auto_pip_reason(input: &AutoPipInfo) -> AutoPipReason {
        input.auto_pip_reason
    }

    /// Whether the tab has audio focus.
    pub fn has_audio_focus(input: &AutoPipInfo) -> bool {
        input.has_audio_focus
    }

    /// Whether the media is playing.
    pub fn is_playing(input: &AutoPipInfo) -> bool {
        input.is_playing
    }

    /// Whether the media was audible recently.
    pub fn was_recently_audible(input: &AutoPipInfo) -> bool {
        input.was_recently_audible
    }

    /// Whether the URL of the page is safe.
    pub fn has_safe_url(input: &AutoPipInfo) -> bool {
        input.has_safe_url
    }

    /// Whether the media engagement conditions are met.
    pub fn meets_media_engagement_conditions(input: &AutoPipInfo) -> bool {
        input.meets_media_engagement_conditions
    }

    /// Whether a content setting blocked the window.
    pub fn blocked_due_to_content_setting(input: &AutoPipInfo) -> bool {
        input.blocked_due_to_content_setting
    }

    /// `Read`: every field is copied. The reason is already a mojom value.
    pub fn read(input: &AutoPipInfoDataView) -> Option<AutoPipInfo> {
        Some(AutoPipInfo {
            auto_pip_reason: AutoPipReasonEnumTraits::from_mojom(input.auto_pip_reason),
            has_audio_focus: input.has_audio_focus,
            is_playing: input.is_playing,
            was_recently_audible: input.was_recently_audible,
            has_safe_url: input.has_safe_url,
            meets_media_engagement_conditions: input.meets_media_engagement_conditions,
            blocked_due_to_content_setting: input.blocked_due_to_content_setting,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &AutoPipInfo) -> AutoPipInfoDataView {
        AutoPipInfoDataView {
            auto_pip_reason: AutoPipReasonEnumTraits::to_mojom(Self::auto_pip_reason(input)),
            has_audio_focus: Self::has_audio_focus(input),
            is_playing: Self::is_playing(input),
            was_recently_audible: Self::was_recently_audible(input),
            has_safe_url: Self::has_safe_url(input),
            meets_media_engagement_conditions: Self::meets_media_engagement_conditions(input),
            blocked_due_to_content_setting: Self::blocked_due_to_content_setting(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(input: &AutoPipInfo) -> AutoPipInfo {
        AutoPipInfoStructTraits::read(&AutoPipInfoStructTraits::to_data_view(input)).expect("valid")
    }

    #[test]
    fn valid_auto_pip_info() {
        let input = AutoPipInfo {
            auto_pip_reason: AutoPipReason::MediaPlayback,
            has_audio_focus: true,
            is_playing: true,
            was_recently_audible: true,
            has_safe_url: true,
            meets_media_engagement_conditions: true,
            blocked_due_to_content_setting: true,
        };
        let output = round_trip(&input);
        assert_eq!(output.auto_pip_reason, input.auto_pip_reason);
        assert_eq!(output.has_audio_focus, input.has_audio_focus);
        assert_eq!(output.is_playing, input.is_playing);
        assert_eq!(output.was_recently_audible, input.was_recently_audible);
        assert_eq!(output.has_safe_url, input.has_safe_url);
        assert_eq!(
            output.meets_media_engagement_conditions,
            input.meets_media_engagement_conditions
        );
        assert_eq!(
            output.blocked_due_to_content_setting,
            input.blocked_due_to_content_setting
        );
    }

    #[test]
    fn default_auto_pip_info() {
        let output = round_trip(&AutoPipInfo::default());
        assert_eq!(output.auto_pip_reason, AutoPipReason::Unknown);
        assert!(!output.has_audio_focus);
        assert!(!output.is_playing);
        assert!(!output.was_recently_audible);
        assert!(!output.has_safe_url);
        assert!(!output.meets_media_engagement_conditions);
        assert!(!output.blocked_due_to_content_setting);
    }

    #[test]
    fn every_reason_round_trips_through_the_mojom_enum() {
        for reason in [
            AutoPipReason::Unknown,
            AutoPipReason::VideoConferencing,
            AutoPipReason::MediaPlayback,
            AutoPipReason::BrowserInitiated,
        ] {
            let mojom = AutoPipReasonEnumTraits::to_mojom(reason);
            assert_eq!(AutoPipReasonEnumTraits::from_mojom(mojom), reason);
        }
    }
}
