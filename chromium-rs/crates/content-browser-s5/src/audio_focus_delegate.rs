// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/media/session/audio_focus_delegate`: the interface that
//! abstracts the audio focus handling of a media session. The implementations
//! are in other files, which are not in this crate.

use chromium_base::token::UnguessableToken;
use chromium_mojom::services::media_session::public::mojom::audio_focus::AudioFocusType;
use chromium_mojom::services::media_session::public::mojom::media_session::MediaSessionInfo;

/// `AudioFocusDelegate::AudioFocusResult`. The values are the C++ enum's, in the
/// same order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFocusResult {
    Success,
    Failed,
    Delayed,
}

/// `content::AudioFocusDelegate`.
pub trait AudioFocusDelegate {
    /// `RequestAudioFocus(audio_focus_type)`.
    fn request_audio_focus(&mut self, audio_focus_type: AudioFocusType) -> AudioFocusResult;

    /// `AbandonAudioFocus()`.
    fn abandon_audio_focus(&mut self);

    /// `GetCurrentFocusType()`: the current focus type of the media session.
    fn get_current_focus_type(&self) -> Option<AudioFocusType>;

    /// `MediaSessionInfoChanged(info)`: called when the state of the media session
    /// changes.
    fn media_session_info_changed(&mut self, info: Option<&MediaSessionInfo>);

    /// `request_id()`: the current request id of the media session.
    fn request_id(&self) -> &UnguessableToken;

    /// `ReleaseRequestId()`: the request id will no longer be used.
    fn release_request_id(&mut self);
}
