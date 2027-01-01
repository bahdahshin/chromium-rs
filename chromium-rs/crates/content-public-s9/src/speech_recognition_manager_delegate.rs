// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/speech_recognition_manager_delegate.{h,cc}`.
//!
//! The header is compiled on Linux and ChromeOS, where `GetRoutingParams`
//! exists (it is not Android). `BindSpeechRecognitionContext` is not compiled
//! on Fuchsia or Android, so Linux has it. The Mojo receiver and the
//! `media::mojom::SpeechRecognitionContext` are in `chromium-mojom`.

use std::collections::BTreeMap;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::media::mojo::mojom::speech_recognition::SpeechRecognitionContext;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use url_s3::origin::Origin;

use crate::speech_recognition_event_listener::SpeechRecognitionEventListener;

/// `content::SpeechRecognitionManagerDelegate`.
pub trait SpeechRecognitionManagerDelegate {
    /// Calls `callback` with whether the user must be asked (`ask_user`) and
    /// whether the recognition is allowed (`is_allowed`).
    fn check_recognition_is_allowed(
        &mut self,
        session_id: i32,
        callback: Box<dyn FnOnce(bool, bool)>,
    );

    fn get_event_listener(&mut self) -> Option<&mut dyn SpeechRecognitionEventListener>;

    /// The C++ default returns an empty map. Not compiled on Android.
    fn get_routing_params(&self, _origin: &Origin) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// Not compiled on Fuchsia or Android.
    fn bind_speech_recognition_context(
        &mut self,
        receiver: PendingReceiver<dyn SpeechRecognitionContext>,
        language: &str,
        render_frame_host_id: &GlobalRenderFrameHostId,
    );
}
