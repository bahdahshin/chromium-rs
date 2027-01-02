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

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::SpeechRecognitionRecognitionContext;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

use crate::speech_recognition_audio_forwarder_config::SpeechRecognitionAudioForwarderConfig;

/// `SpeechRecognitionManager::kSessionIDInvalid`.
pub const SESSION_ID_INVALID: i32 = 0;

thread_local! {
    /// `SpeechRecognitionManager::manager_for_tests_`. The manager is kept
    /// type-erased, and `get_instance` checks its type when it is read.
    static MANAGER_FOR_TESTS: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// `SpeechRecognitionManager::SetManagerForTesting`: sets the manager of this
/// thread. `None` clears it.
pub fn set_manager_for_testing<M: SpeechRecognitionManager + 'static>(manager: Option<Rc<M>>) {
    let erased: Option<Rc<dyn Any>> = manager.map(|manager| manager as Rc<dyn Any>);
    MANAGER_FOR_TESTS.with(|slot| *slot.borrow_mut() = erased);
}

/// `SpeechRecognitionManager::GetInstance`: the manager set for testing in this
/// thread, if it is of type `M`. The process-wide manager is in another slice.
pub fn get_instance<M: SpeechRecognitionManager + 'static>() -> Option<Rc<M>> {
    MANAGER_FOR_TESTS.with(|slot| slot.borrow().clone()?.downcast::<M>().ok())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeManager;

    impl SpeechRecognitionManager for FakeManager {
        type SessionConfig = ();
        type SessionContext = ();
        type SessionReceiver = ();
        type SessionClientRemote = ();

        fn create_session(&self, _config: &()) -> i32 {
            1
        }

        fn create_session_with_pipes(
            &self,
            _config: &(),
            _session_receiver: PendingReceiver<()>,
            _client_remote: PendingRemote<()>,
            _audio_forwarder_config: Option<SpeechRecognitionAudioForwarderConfig>,
        ) -> i32 {
            2
        }

        fn start_session(&self, _session_id: i32) {}

        fn abort_session(&self, _session_id: i32) {}

        fn abort_all_sessions_for_render_frame(&self, _global_id: GlobalRenderFrameHostId) {}

        fn stop_audio_capture_for_session(&self, _session_id: i32) {}

        fn update_recognition_context_for_session(
            &self,
            _session_id: i32,
            _recognition_context: &SpeechRecognitionRecognitionContext,
        ) {
        }

        fn get_session_config(&self, _session_id: i32) -> &() {
            &()
        }

        fn get_session_context(&self, _session_id: i32) {}

        fn use_on_device_speech_recognition(&self, _config: &()) -> bool {
            false
        }
    }

    #[test]
    fn session_id_invalid_is_zero() {
        assert_eq!(SESSION_ID_INVALID, 0);
    }

    #[test]
    fn get_instance_is_none_without_a_test_manager() {
        set_manager_for_testing::<FakeManager>(None);
        assert!(get_instance::<FakeManager>().is_none());
    }

    #[test]
    fn get_instance_returns_the_manager_set_for_testing() {
        let manager = Rc::new(FakeManager);
        set_manager_for_testing(Some(Rc::clone(&manager)));
        let found = get_instance::<FakeManager>();
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &manager)));
        assert_eq!(manager.create_session(&()), 1);
        set_manager_for_testing::<FakeManager>(None);
        assert!(get_instance::<FakeManager>().is_none());
    }
}
