// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/media_session.h`.
//!
//! The media session of a `WebContents` manages audio focus and the players of
//! the tab. The class has no code of its own: its implementation is in
//! `content/browser/media/session`, which is not in this slice.
//!
//! Differences from the C++:
//!
//! - The static functions are the methods of [`MediaSessionStatics`]. The
//!   `WebContents`, `BrowserContext` and session types are associated types.
//! - `GetWebContentsFromRequestId(const std::string&)` is
//!   [`MediaSessionStatics::get_web_contents_from_request_id_str`], as Rust
//!   has one name per function.
//! - Pointers that C++ returns, and that may be null, are `Option`.

use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::media_session::public::mojom::media_session as mojom;
use mojom::{MediaMetadata, MediaPosition, MediaSessionAction, MediaSessionInfo};

/// `content::MediaSession`: the media session of one `WebContents`.
///
/// The methods that the C++ class overrides from `media_session.mojom.MediaSession`
/// are declared here, with the same signatures, at the end of the trait. The
/// other methods of that interface are not declared in this header, so they are
/// not here. The mojo binding is made by the embedder, which forwards each call
/// of the interface to these methods.
pub trait MediaSession {
    /// The observer of a player, which is `MediaSessionPlayerObserver` in C++.
    type PlayerObserver: ?Sized;
    /// The frame that the session is routed to, which is `RenderFrameHost`.
    type RenderFrameHost: ?Sized;

    /// `DidReceiveAction`: a user action was performed.
    fn did_receive_action(&self, action: MediaSessionAction);

    /// `AddPlayer`: adds a player to the session. Returns whether the player
    /// was added.
    fn add_player(&self, observer: &Self::PlayerObserver, player_id: i32) -> bool;

    /// `RemovePlayer`: removes a player from the session.
    fn remove_player(&self, observer: &Self::PlayerObserver, player_id: i32);

    /// `OnPlayerPaused`: a player was paused in the content.
    fn on_player_paused(&self, observer: &Self::PlayerObserver, player_id: i32);

    /// `RebuildAndNotifyMediaPositionChanged`: the position of the session may
    /// have changed.
    fn rebuild_and_notify_media_position_changed(&self);

    /// `SetDuckingVolumeMultiplier`: the volume multiplier while ducking.
    fn set_ducking_volume_multiplier(&self, multiplier: f64);

    /// `SetAudioFocusGroupId`: the audio focus group. Sessions in one group
    /// can share audio focus, if the platform supports grouping.
    fn set_audio_focus_group_id(&self, group_id: &UnguessableToken);

    /// `GetRoutedFrame`: the frame of the routed service, or else the top-most
    /// frame with an active media player.
    fn get_routed_frame(&self) -> Option<&Self::RenderFrameHost>;

    /// `GetMediaSessionInfoSync`: the information, for a one-off request.
    fn get_media_session_info_sync(&self) -> MediaSessionInfo;

    /// `GetMediaSessionPosition`: the position, for a one-off request.
    fn get_media_session_position(&self) -> Option<MediaPosition>;

    /// `GetMediaSessionMetadata`: the metadata, for a one-off request.
    fn get_media_session_metadata(&self) -> &MediaMetadata;

    /// `GetMediaSessionActionsSync`: the actions, for a one-off request.
    fn get_media_session_actions_sync(&self) -> Vec<MediaSessionAction>;

    /// `ReportAutoPictureInPictureInfoChanged`: tells all players that the
    /// automatic picture-in-picture information has changed.
    fn report_auto_picture_in_picture_info_changed(&self);

    /// `RebuildAndNotifyMetadataChanged`: notifies the observers when the
    /// metadata has changed.
    fn rebuild_and_notify_metadata_changed(&self);

    // The methods that the C++ class overrides from the mojom interface.

    /// `GetMediaSessionInfo`: returns the information about the session.
    fn get_media_session_info(&self, callback: Box<dyn FnOnce(mojom::MediaSessionInfo)>);

    /// `GetDebugInfo`: returns debug information about the session.
    fn get_debug_info(&self, callback: Box<dyn FnOnce(mojom::MediaSessionDebugInfo)>);

    /// `StartDucking`: the volume multiplier is reduced.
    fn start_ducking(&self);

    /// `StopDucking`: the volume multiplier is recovered.
    fn stop_ducking(&self);

    /// `Suspend`: suspends the session. `suspend_type` is the origin of the
    /// request.
    fn suspend(&self, suspend_type: mojom::MediaSession_SuspendType);

    /// `Resume`: resumes the session. `suspend_type` is the origin of the
    /// request.
    fn resume(&self, suspend_type: mojom::MediaSession_SuspendType);

    /// `AddObserver`: adds an observer of the session.
    fn add_observer(
        &self,
        observer: chromium_mojom::bindings::PendingRemote<dyn mojom::MediaSessionObserver>,
    );

    /// `PreviousTrack`: skips to the previous track, if there is one.
    fn previous_track(&self);

    /// `NextTrack`: skips to the next track, if there is one.
    fn next_track(&self);

    /// `SkipAd`.
    fn skip_ad(&self);

    /// `Seek`: seeks by `seek_time` from the current position, which may be
    /// negative. Not zero.
    fn seek(&self, seek_time: TimeDelta);

    /// `Stop`: stops the session. `suspend_type` is the origin of the request.
    fn stop(&self, suspend_type: mojom::MediaSession_SuspendType);

    /// `GetMediaImageBitmap`: downloads the bitmap of `image` that is at least
    /// `minimum_size_px`, and closest to `desired_size_px`. The callback gets
    /// `None` when the download fails, the image is too small, or it did not
    /// come from the session.
    fn get_media_image_bitmap(
        &self,
        image: mojom::MediaImage,
        minimum_size_px: i32,
        desired_size_px: i32,
        callback: Box<dyn FnOnce(Option<mojom::MediaImageBitmap>)>,
    );

    /// `SeekTo`: seeks to a non-negative `seek_time` from the beginning of the
    /// media.
    fn seek_to(&self, seek_time: TimeDelta);

    /// `ScrubTo`: scrubs to a non-negative `seek_time` from the beginning of
    /// the media. `SeekTo` finishes the scrub.
    fn scrub_to(&self, seek_time: TimeDelta);

    /// `EnterPictureInPicture`.
    fn enter_picture_in_picture(&self);

    /// `ExitPictureInPicture`.
    fn exit_picture_in_picture(&self);

    /// `GetVisibility`: whether a player has a video that is visible enough.
    /// The callback gets that answer. The threshold is the visibility threshold
    /// of the HTML video element.
    fn get_visibility(&self, callback: Box<dyn FnOnce(bool)>);

    /// `SaveVideoFrame`: saves the current video frame.
    fn save_video_frame(&self);
}

/// The static functions of `content::MediaSession`.
pub trait MediaSessionStatics {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// The session of a `WebContents`.
    type Session: MediaSession + ?Sized;

    /// `Get`: the session of `contents`. Creates one if none exists.
    fn get(contents: &Self::WebContents) -> &Self::Session;

    /// `GetIfExists`: the session of `contents`, if it exists.
    fn get_if_exists(contents: &Self::WebContents) -> Option<&Self::Session>;

    /// `GetSourceId`: the source identity of the browser context. Set on the
    /// first call.
    fn get_source_id(browser_context: &Self::BrowserContext) -> &UnguessableToken;

    /// `MaybeGetSourceId`: the source identity, if it was already set by
    /// [`MediaSessionStatics::get_source_id`].
    fn maybe_get_source_id(browser_context: &Self::BrowserContext) -> Option<&UnguessableToken>;

    /// `GetWebContentsFromRequestId(const UnguessableToken&)`.
    fn get_web_contents_from_request_id(
        request_id: &UnguessableToken,
    ) -> Option<&Self::WebContents>;

    /// `GetWebContentsFromRequestId(const std::string&)`. Media item IDs share
    /// one namespace of tokens and strings.
    fn get_web_contents_from_request_id_str(request_id: &str) -> Option<&Self::WebContents>;

    /// `GetRequestIdFromWebContents`.
    fn get_request_id_from_web_contents(web_contents: &Self::WebContents) -> &UnguessableToken;

    /// `FlushObserversForTesting`: waits until all the observers of the session
    /// of `contents` have received their messages.
    fn flush_observers_for_testing(contents: &Self::WebContents);
}
