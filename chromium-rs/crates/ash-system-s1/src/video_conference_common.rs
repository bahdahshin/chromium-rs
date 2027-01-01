// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/video_conference/video_conference_common.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use url_s2::gurl::GURL;

/// `TitleChangeInfo`: the id and the new title of a video conference app whose
/// title changed. The title is UTF-16, as `std::u16string` is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleChangeInfo {
    /// The unique id of a video conference web app. None for the empty token.
    pub id: Option<UnguessableToken>,
    /// The app's new title.
    pub new_title: Vec<u16>,
}

/// `VideoConferenceAppUpdate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoConferenceAppUpdate {
    /// `kNone`.
    #[default]
    None,
    /// `kAppAdded`.
    AppAdded,
    /// `kAppRemoved`.
    AppRemoved,
}

/// `VideoConferenceClientUpdate`: a notification from a client, for the video
/// conference tray.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoConferenceClientUpdate {
    /// The client just added or removed a video conference app.
    pub added_or_removed_app: VideoConferenceAppUpdate,
    /// The title change. Present only if this update was triggered by a title
    /// change.
    pub title_change_info: Option<TitleChangeInfo>,
}

impl VideoConferenceClientUpdate {
    /// `VideoConferenceClientUpdate(update_type)`.
    pub fn new(update_type: VideoConferenceAppUpdate) -> Self {
        Self {
            added_or_removed_app: update_type,
            title_change_info: None,
        }
    }
}

/// `kVideoConferenceBubbleHorizontalPadding`.
pub const VIDEO_CONFERENCE_BUBBLE_HORIZONTAL_PADDING: i32 = 16;

/// `kReturnToAppIconSize`.
pub const RETURN_TO_APP_ICON_SIZE: i32 = 20;

/// `kGradientAnimationDuration`: the gradient animation on the Image and Create
/// with AI buttons.
pub const GRADIENT_ANIMATION_DURATION: TimeDelta = TimeDelta::from_millis(3120);

/// `VideoConferenceMediaState`: the aggregated attributes of media apps from
/// one or more clients.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoConferenceMediaState {
    /// At least one media app is running on the client(s).
    pub has_media_app: bool,
    /// At least one media app has camera permission on the client(s).
    pub has_camera_permission: bool,
    /// At least one media app has microphone permission on the client(s).
    pub has_microphone_permission: bool,
    /// At least one media app is capturing the camera on the client(s).
    pub is_capturing_camera: bool,
    /// At least one media app is capturing the microphone on the client(s).
    pub is_capturing_microphone: bool,
    /// At least one media app is capturing the screen on the client(s).
    pub is_capturing_screen: bool,
}

/// `VideoConferenceMediaUsageStatus`: the aggregated media usage of a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoConferenceMediaUsageStatus {
    /// The client.
    pub client_id: UnguessableToken,
    /// The state of the client's media apps.
    pub state: VideoConferenceMediaState,
}

impl VideoConferenceMediaUsageStatus {
    /// `VideoConferenceMediaUsageStatus(client_id)`: the state is empty.
    pub fn new(client_id: UnguessableToken) -> Self {
        Self {
            client_id,
            state: VideoConferenceMediaState::default(),
        }
    }
}

/// `VideoConferenceAppType`: the native app type used by the in-process video
/// conference pipeline. The values are persisted to logs, and are never reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoConferenceAppType {
    /// `kBrowserUnknown`.
    #[default]
    BrowserUnknown = 0,
    /// `kChromeTab`.
    ChromeTab = 1,
    /// `kChromeExtension`.
    ChromeExtension = 2,
    /// `kChromeApp`.
    ChromeApp = 3,
    /// `kWebApp`.
    WebApp = 4,
    /// `kArcApp`.
    ArcApp = 5,
    /// `kAppServiceUnknown`.
    AppServiceUnknown = 6,
    /// `kCrostiniVm`.
    CrostiniVm = 7,
    /// `kPluginVm`. Deprecated. Do not reuse.
    PluginVm = 8,
    /// `kBorealis`.
    Borealis = 9,
    /// `kAshClientUnknown`.
    AshClientUnknown = 10,
    /// `kAshCaptureMode`.
    AshCaptureMode = 11,
}

impl VideoConferenceAppType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AshCaptureMode;
}

/// `VideoConferenceMediaAppInfo`: a native media app of the in-process video
/// conference pipeline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoConferenceMediaAppInfo {
    /// The unique id of the app. None for the empty token.
    pub id: Option<UnguessableToken>,
    /// The last time the app was active.
    pub last_activity_time: Time,
    /// The app is capturing the camera.
    pub is_capturing_camera: bool,
    /// The app is capturing the microphone.
    pub is_capturing_microphone: bool,
    /// The app is capturing the screen.
    pub is_capturing_screen: bool,
    /// The title, in UTF-16.
    pub title: Vec<u16>,
    /// The URL of the app, if it has one.
    pub url: Option<GURL>,
    /// The type of the app.
    pub app_type: VideoConferenceAppType,
}

/// `VideoConferenceMediaDevice`: the media devices that a video conferencing
/// app can capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoConferenceMediaDevice {
    /// `kMicrophone`.
    Microphone,
    /// `kCamera`.
    Camera,
}

/// `VideoConferenceManagerClient`: the interface that the Ash and Chrome
/// clients implement to work with the `VideoConferenceManagerAsh`.
pub trait VideoConferenceManagerClient {
    /// Returns the media apps that this client tracks.
    fn get_media_apps(&mut self) -> Vec<VideoConferenceMediaAppInfo>;

    /// Opens and focuses the media app with `id`. Returns whether the client
    /// handled the request.
    fn return_to_app(&mut self, id: &UnguessableToken) -> bool;

    /// Informs the client of the system or hardware status of `device`.
    /// Returns whether the client handled the update.
    fn set_system_media_device_status(
        &mut self,
        device: VideoConferenceMediaDevice,
        enabled: bool,
    ) -> bool;
}

/// `VideoConferenceManagerBase`: the public interface of
/// `VideoConferenceManagerAsh` that `VideoConferenceTrayController` uses.
pub trait VideoConferenceManagerBase {
    /// Gets all media apps from `VideoConferenceManagerAsh` and runs `callback`
    /// with them.
    fn get_media_apps(&mut self, callback: Box<dyn FnOnce(Vec<VideoConferenceMediaAppInfo>)>);

    /// Asks `VideoConferenceManagerAsh` to return to the app with `id`.
    fn return_to_app(&mut self, id: &UnguessableToken);

    /// Sets whether `device` is enabled at the system or hardware level.
    fn set_system_media_device_status(&mut self, device: VideoConferenceMediaDevice, enabled: bool);

    /// Called when the CreateBackgroundImage button is clicked.
    fn create_background_image(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_update_defaults_to_no_change() {
        let update = VideoConferenceClientUpdate::default();
        assert_eq!(update.added_or_removed_app, VideoConferenceAppUpdate::None);
        assert!(update.title_change_info.is_none());

        let added = VideoConferenceClientUpdate::new(VideoConferenceAppUpdate::AppAdded);
        assert_eq!(
            added.added_or_removed_app,
            VideoConferenceAppUpdate::AppAdded
        );
        assert!(added.title_change_info.is_none());
    }

    #[test]
    fn media_usage_status_starts_empty() {
        let client = UnguessableToken::deserialize(1, 2).expect("a token that is not zero");
        let status = VideoConferenceMediaUsageStatus::new(client);
        assert_eq!(status.client_id, client);
        assert_eq!(status.state, VideoConferenceMediaState::default());
        assert!(!status.state.has_media_app);
        assert!(!status.state.is_capturing_screen);
    }

    #[test]
    fn media_app_info_defaults() {
        let info = VideoConferenceMediaAppInfo::default();
        assert_eq!(info.app_type, VideoConferenceAppType::BrowserUnknown);
        assert!(info.url.is_none());
        assert!(info.title.is_empty());
        assert!(!info.is_capturing_camera);
        assert_eq!(VideoConferenceAppType::MAX_VALUE as i32, 11);
    }

    #[test]
    fn constants() {
        assert_eq!(VIDEO_CONFERENCE_BUBBLE_HORIZONTAL_PADDING, 16);
        assert_eq!(RETURN_TO_APP_ICON_SIZE, 20);
        assert_eq!(GRADIENT_ANIMATION_DURATION.in_millis(), 3120);
    }

    #[test]
    fn title_change_info_defaults_to_empty() {
        let info = TitleChangeInfo::default();
        assert!(info.new_title.is_empty());
        assert_eq!(info.id, None);
    }
}
