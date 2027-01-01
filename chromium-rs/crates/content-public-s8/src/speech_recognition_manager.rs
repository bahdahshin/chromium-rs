// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/speech_recognition_manager.h`: the manager
//! of the speech recognition sessions.
//!
//! The configuration and context of a session are structs of other headers,
//! and so are the mojo types of the session. They are associated types here.
//! `GetInstance` and `SetManagerForTesting` are the process-wide object of the
//! C++ code. The test manager is kept per thread here.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::SpeechRecognitionRecognitionContext;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

use crate::speech_recognition_audio_forwarder_config::SpeechRecognitionAudioForwarderConfig;

/// `SpeechRecognitionManager::kSessionIDInvalid`.
pub const SESSION_ID_INVALID: i32 = 0;

thread_local! {
    /// `SpeechRecognitionManager::manager_for_tests_`. It holds the type-erased
    /// manager, so it is kept as `Rc<dyn ...>` with the trait object below.
    static MANAGER_FOR_TESTS: RefCell<Option<Rc<dyn SpeechRecognitionManagerHandle>>> =
        const { RefCell::new(None) };
}

/// `SpeechRecognitionManager::SetManagerForTesting`.
pub fn set_manager_for_testing(manager: Option<Rc<dyn SpeechRecognitionManagerHandle>>) {
    MANAGER_FOR_TESTS.with(|slot| *slot.borrow_mut() = manager);
}

/// `SpeechRecognitionManager::GetInstance`: the manager set for testing in this
/// thread, if any. The process-wide manager is in another slice.
pub fn get_instance() -> Option<Rc<dyn SpeechRecognitionManagerHandle>> {
    MANAGER_FOR_TESTS.with(|slot| slot.borrow().clone())
}

/// The object-safe part of `content::SpeechRecognitionManager`, used for the
/// instance of this thread. The session config and context are associated
/// types of `SpeechRecognitionManager`.
pub trait SpeechRecognitionManagerHandle {}

/// `content::SpeechRecognitionManager`.
pub trait SpeechRecognitionManager {
    /// `SpeechRecognitionSessionConfig`.
    type SessionConfig;
    /// `SpeechRecognitionSessionContext`.
    type SessionContext;
    /// `mojo::PendingReceiver<media::mojom::SpeechRecognitionSession>`.
    type SessionReceiver;
    /// `mojo::PendingRemote<media::mojom::SpeechRecognitionSessionClient>`.
    type SessionClientRemote;

    /// `CreateSession(config)`.
    fn create_session(&self, config: &Self::SessionConfig) -> i32;

    /// `CreateSession(config, session_receiver, client_remote,
    /// audio_forwarder_config)`.
    fn create_session_with_pipes(
        &self,
        config: &Self::SessionConfig,
        session_receiver: PendingReceiver<Self::SessionReceiver>,
        client_remote: PendingRemote<Self::SessionClientRemote>,
        audio_forwarder_config: Option<SpeechRecognitionAudioForwarderConfig>,
    ) -> i32;

    /// `StartSession`.
    fn start_session(&self, session_id: i32);

    /// `AbortSession`.
    fn abort_session(&self, session_id: i32);

    /// `AbortAllSessionsForRenderFrame`.
    fn abort_all_sessions_for_render_frame(&self, global_id: GlobalRenderFrameHostId);

    /// `StopAudioCaptureForSession`.
    fn stop_audio_capture_for_session(&self, session_id: i32);

    /// `UpdateRecognitionContextForSession`.
    fn update_recognition_context_for_session(
        &self,
        session_id: i32,
        recognition_context: &SpeechRecognitionRecognitionContext,
    );

    /// `GetSessionConfig`.
    fn get_session_config(&self, session_id: i32) -> &Self::SessionConfig;

    /// `GetSessionContext`.
    fn get_session_context(&self, session_id: i32) -> Self::SessionContext;

    /// `UseOnDeviceSpeechRecognition`.
    fn use_on_device_speech_recognition(&self, config: &Self::SessionConfig) -> bool;
}
