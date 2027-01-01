// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/media_message_center/media_notification_item.h` and
//! `.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::media_session::public::mojom::media_session::MediaSessionAction;

/// The name of the histogram used when recording user actions.
pub const USER_ACTION_HISTOGRAM_NAME: &str = "Media.Notification.UserAction";

/// The name of the histogram used when recording user actions for Cast
/// notifications.
pub const CAST_USER_ACTION_HISTOGRAM_NAME: &str = "Media.Notification.Cast.UserAction";

/// The name of the histogram used when recording the source.
pub const SOURCE_HISTOGRAM_NAME: &str = "Media.Notification.Source";

/// `media_message_center::Source`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Unknown = 0,
    Web = 1,
    /// Obsolete.
    Assistant = 2,
    Arc = 3,
    LocalCastSession = 4,
    NonLocalCastSession = 5,
    CastDevicePicker = 6,
}

impl Source {
    /// `kMaxValue`.
    pub const MAX_VALUE: Source = Source::CastDevicePicker;
}

/// `media_message_center::SourceType`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceType {
    LocalMediaSession = 0,
    Cast = 1,
    PresentationRequest = 2,
}

impl SourceType {
    /// `kMaxValue`.
    pub const MAX_VALUE: SourceType = SourceType::PresentationRequest;
}

/// `media_message_center::MediaNotificationItem`: a media notification and the
/// actions that the notification view can send to it.
///
/// `View` is the `MediaNotificationView` of the notification UI, which is not
/// ported in this slice.
pub trait MediaNotificationItem {
    /// `MediaNotificationView`.
    type View: ?Sized;

    /// Called by the view when created or destroyed. `None` when destroyed.
    fn set_view(&mut self, view: Option<&Self::View>);

    /// Called by the view when a button is pressed.
    fn on_media_session_action_button_pressed(&mut self, action: MediaSessionAction);

    /// Called by the view when the progress bar is clicked to seek.
    fn seek_to(&mut self, time: TimeDelta);

    /// Hides the media notification.
    fn dismiss(&mut self);

    /// Called by the view when the volume is set.
    fn set_volume(&mut self, volume: f32);

    /// Called by the view when the mute button is clicked.
    fn set_mute(&mut self, mute: bool);

    /// Called by the service when a Remote Playback session is started.
    fn request_media_remoting(&mut self) -> bool;

    /// The source of the media item, for recording metrics.
    fn get_source(&self) -> Source;

    /// The source type of the media item.
    fn get_source_type(&self) -> SourceType;

    /// The ID of the source of the media session, if it has one.
    fn get_source_id(&self) -> Option<UnguessableToken>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names_and_maximums() {
        assert_eq!(USER_ACTION_HISTOGRAM_NAME, "Media.Notification.UserAction");
        assert_eq!(
            CAST_USER_ACTION_HISTOGRAM_NAME,
            "Media.Notification.Cast.UserAction"
        );
        assert_eq!(SOURCE_HISTOGRAM_NAME, "Media.Notification.Source");
        assert_eq!(Source::MAX_VALUE, Source::CastDevicePicker);
        assert_eq!(SourceType::MAX_VALUE, SourceType::PresentationRequest);
    }
}
