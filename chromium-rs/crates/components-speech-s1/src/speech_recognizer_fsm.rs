// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/speech/speech_recognizer_fsm.{h,cc}`.
//!
//! [`SpeechRecognizerFsm`] is the finite state machine of a speech recognizer.
//! The transition table is [`SpeechRecognizerFsm::execute_transition_and_get_next_state`].
//! The handlers of each transition are the trait methods, which the owner of
//! the state machine implements.

use std::sync::Arc;

use chromium_mojom::media::mojo::mojom::audio_data::AudioDataS16;
use chromium_mojom::media::mojo::mojom::speech_recognition_error::{
    SpeechAudioErrorDetails, SpeechRecognitionError,
};
use chromium_mojom::media::mojo::mojom::speech_recognition_error_code::SpeechRecognitionErrorCode;
use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::SpeechRecognitionRecognitionContext;
use chromium_mojom::media::mojo::mojom::speech_recognition_result::WebSpeechRecognitionResult;

use crate::audio_buffer::AudioChunk;

/// `SpeechRecognizerFsm::FSMState`: the states of the recognizer, in
/// sequential order. The values are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FsmState {
    #[default]
    Idle = 0,
    Preparing = 1,
    Starting = 2,
    EstimatingEnvironment = 3,
    WaitingForSpeech = 4,
    Recognizing = 5,
    WaitingFinalResult = 6,
    Ended = 7,
}

/// `SpeechRecognizerFsm::FSMEvent`: the events of the recognizer. The values
/// are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FsmEvent {
    #[default]
    Abort = 0,
    Prepare = 1,
    Start = 2,
    StopCapture = 3,
    AudioData = 4,
    EngineResult = 5,
    UpdateRecognitionContext = 6,
    EngineError = 7,
    AudioError = 8,
}

/// `SpeechRecognizerFsm::FSMEventArgs`: an event and the data it carries.
///
/// The event is created with [`FsmEventArgs::new`]. The other fields are set
/// by the caller, and are empty by default.
#[derive(Clone, Debug, PartialEq)]
pub struct FsmEventArgs {
    pub event: FsmEvent,
    pub audio_data: Option<AudioDataS16>,
    pub audio_chunk: Option<Arc<AudioChunk>>,
    pub engine_results: Vec<WebSpeechRecognitionResult>,
    pub recognition_context: SpeechRecognitionRecognitionContext,
    pub engine_error: SpeechRecognitionError,
}

impl FsmEventArgs {
    /// Creates the arguments of `event_value`, with no data and an error of
    /// kNone.
    pub fn new(event_value: FsmEvent) -> Self {
        Self {
            event: event_value,
            audio_data: None,
            audio_chunk: None,
            engine_results: Vec::new(),
            recognition_context: SpeechRecognitionRecognitionContext::default(),
            engine_error: SpeechRecognitionError {
                code: SpeechRecognitionErrorCode::kNone,
                details: SpeechAudioErrorDetails::kNone,
            },
        }
    }
}

/// The data that the C++ base class `SpeechRecognizerFsm` holds: the state and
/// whether an event is being dispatched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FsmBase {
    /// `state_`: the current state.
    pub state: FsmState,
    /// `is_dispatching_event_`: true while an event is being dispatched.
    pub is_dispatching_event: bool,
}

/// `SpeechRecognizerFsm`: the state machine of a speech recognizer.
///
/// An implementation keeps a [`FsmBase`], and implements the handlers. The
/// handlers return the next state. [`Self::execute_transition_and_get_next_state`]
/// chooses the handler from the current state and the event; it does not set
/// the state itself.
pub trait SpeechRecognizerFsm {
    /// The state and the dispatch flag.
    fn fsm_base(&self) -> &FsmBase;

    /// The state and the dispatch flag, which can be changed.
    fn fsm_base_mut(&mut self) -> &mut FsmBase;

    /// The current state, `state_`.
    fn state(&self) -> FsmState {
        self.fsm_base().state
    }

    /// Entry point for pushing any new external event into the recognizer FSM.
    fn dispatch_event(&mut self, event_args: &FsmEventArgs);

    /// Processes audio that is pushed to the recognizer.
    fn process_audio_pipeline(&mut self, event_args: &FsmEventArgs);

    /// Prepares the recognition.
    fn prepare_recognition(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Starts recording the audio.
    fn start_recording(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Starts the recognition engine.
    fn start_recognition_engine(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Waits until the environment estimation is complete.
    fn wait_environment_estimation_completion(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Waits for the user to speak, or for the timeout.
    fn detect_user_speech_or_timeout(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Stops the capture, and waits for the final result.
    fn stop_capture_and_wait_for_result(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Processes a result that is not final.
    fn process_intermediate_result(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Processes the final result.
    fn process_final_result(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Aborts without reporting an error.
    fn abort_silently(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Aborts and reports the error of the event.
    fn abort_with_error(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Aborts and reports `error`.
    fn abort(&mut self, error: &SpeechRecognitionError) -> FsmState;

    /// Detects the end of the speech.
    fn detect_end_of_speech(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Updates the recognition context.
    fn update_recognition_context(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// Does nothing, and keeps the state.
    fn do_nothing(&self, event_args: &FsmEventArgs) -> FsmState;

    /// Handles an event that is not possible in the current state.
    fn not_feasible(&mut self, event_args: &FsmEventArgs) -> FsmState;

    /// `ExecuteTransitionAndGetNextState`: runs the handler of the current
    /// state and event, and returns the next state.
    fn execute_transition_and_get_next_state(&mut self, event_args: &FsmEventArgs) -> FsmState {
        let event = event_args.event;
        match self.state() {
            FsmState::Idle => match event {
                FsmEvent::Abort => self.abort_silently(event_args),
                FsmEvent::Prepare => self.prepare_recognition(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture => self.abort_silently(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                // Corner cases related to queued messages being lately
                // dispatched.
                FsmEvent::AudioData
                | FsmEvent::EngineResult
                | FsmEvent::EngineError
                | FsmEvent::AudioError => self.do_nothing(event_args),
            },
            FsmState::Preparing => match event {
                FsmEvent::Abort => self.abort_silently(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.start_recording(event_args),
                FsmEvent::StopCapture => self.abort_silently(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::AudioData
                | FsmEvent::EngineResult
                | FsmEvent::EngineError
                | FsmEvent::AudioError => self.do_nothing(event_args),
            },
            FsmState::Starting => match event {
                FsmEvent::Abort => self.abort_with_error(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture => self.abort_silently(event_args),
                FsmEvent::AudioData => self.start_recognition_engine(event_args),
                FsmEvent::EngineResult => {
                    if event_args.audio_data.is_some() {
                        self.process_intermediate_result(event_args)
                    } else {
                        self.not_feasible(event_args)
                    }
                }
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::EngineError | FsmEvent::AudioError => self.abort_with_error(event_args),
            },
            FsmState::EstimatingEnvironment => match event {
                FsmEvent::Abort => self.abort_with_error(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture => self.stop_capture_and_wait_for_result(event_args),
                FsmEvent::AudioData => self.wait_environment_estimation_completion(event_args),
                FsmEvent::EngineResult => self.process_intermediate_result(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::EngineError | FsmEvent::AudioError => self.abort_with_error(event_args),
            },
            FsmState::WaitingForSpeech => match event {
                FsmEvent::Abort => self.abort_with_error(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture => self.stop_capture_and_wait_for_result(event_args),
                FsmEvent::AudioData => self.detect_user_speech_or_timeout(event_args),
                FsmEvent::EngineResult => self.process_intermediate_result(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::EngineError | FsmEvent::AudioError => self.abort_with_error(event_args),
            },
            FsmState::Recognizing => match event {
                FsmEvent::Abort => self.abort_with_error(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture => self.stop_capture_and_wait_for_result(event_args),
                FsmEvent::AudioData => self.detect_end_of_speech(event_args),
                FsmEvent::EngineResult => self.process_intermediate_result(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::EngineError | FsmEvent::AudioError => self.abort_with_error(event_args),
            },
            FsmState::WaitingFinalResult => match event {
                FsmEvent::Abort => self.abort_with_error(event_args),
                FsmEvent::Prepare => self.not_feasible(event_args),
                FsmEvent::Start => self.not_feasible(event_args),
                FsmEvent::StopCapture | FsmEvent::AudioData => self.do_nothing(event_args),
                FsmEvent::EngineResult => self.process_final_result(event_args),
                FsmEvent::UpdateRecognitionContext => self.update_recognition_context(event_args),
                FsmEvent::EngineError | FsmEvent::AudioError => self.abort_with_error(event_args),
            },
            FsmState::Ended => self.do_nothing(event_args),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Records the name of each handler that runs.
    #[derive(Default)]
    struct RecordingFsm {
        base: FsmBase,
        calls: RefCell<Vec<&'static str>>,
    }

    impl RecordingFsm {
        fn with_state(state: FsmState) -> Self {
            Self {
                base: FsmBase {
                    state,
                    is_dispatching_event: false,
                },
                calls: RefCell::new(Vec::new()),
            }
        }

        fn record(&self, name: &'static str) -> FsmState {
            self.calls.borrow_mut().push(name);
            FsmState::Idle
        }

        fn last_call(&self) -> Option<&'static str> {
            self.calls.borrow().last().copied()
        }
    }

    impl SpeechRecognizerFsm for RecordingFsm {
        fn fsm_base(&self) -> &FsmBase {
            &self.base
        }
        fn fsm_base_mut(&mut self) -> &mut FsmBase {
            &mut self.base
        }
        fn dispatch_event(&mut self, _event_args: &FsmEventArgs) {
            self.calls.borrow_mut().push("dispatch_event");
        }
        fn process_audio_pipeline(&mut self, _event_args: &FsmEventArgs) {
            self.calls.borrow_mut().push("process_audio_pipeline");
        }
        fn prepare_recognition(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("prepare_recognition")
        }
        fn start_recording(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("start_recording")
        }
        fn start_recognition_engine(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("start_recognition_engine")
        }
        fn wait_environment_estimation_completion(
            &mut self,
            _event_args: &FsmEventArgs,
        ) -> FsmState {
            self.record("wait_environment_estimation_completion")
        }
        fn detect_user_speech_or_timeout(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("detect_user_speech_or_timeout")
        }
        fn stop_capture_and_wait_for_result(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("stop_capture_and_wait_for_result")
        }
        fn process_intermediate_result(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("process_intermediate_result")
        }
        fn process_final_result(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("process_final_result")
        }
        fn abort_silently(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("abort_silently")
        }
        fn abort_with_error(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("abort_with_error")
        }
        fn abort(&mut self, _error: &SpeechRecognitionError) -> FsmState {
            self.record("abort")
        }
        fn detect_end_of_speech(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("detect_end_of_speech")
        }
        fn update_recognition_context(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("update_recognition_context")
        }
        fn do_nothing(&self, _event_args: &FsmEventArgs) -> FsmState {
            self.calls.borrow_mut().push("do_nothing");
            self.state()
        }
        fn not_feasible(&mut self, _event_args: &FsmEventArgs) -> FsmState {
            self.record("not_feasible")
        }
    }

    fn route(state: FsmState, event: FsmEvent) -> Option<&'static str> {
        let mut fsm = RecordingFsm::with_state(state);
        fsm.execute_transition_and_get_next_state(&FsmEventArgs::new(event));
        fsm.last_call()
    }

    #[test]
    fn event_args_start_empty() {
        let args = FsmEventArgs::new(FsmEvent::Prepare);
        assert_eq!(args.event, FsmEvent::Prepare);
        assert!(args.audio_data.is_none());
        assert!(args.audio_chunk.is_none());
        assert!(args.engine_results.is_empty());
        assert_eq!(args.engine_error.code, SpeechRecognitionErrorCode::kNone);
        assert_eq!(args.engine_error.details, SpeechAudioErrorDetails::kNone);
    }

    #[test]
    fn idle_routes_queued_messages_to_do_nothing() {
        assert_eq!(
            route(FsmState::Idle, FsmEvent::AudioData),
            Some("do_nothing")
        );
        assert_eq!(
            route(FsmState::Idle, FsmEvent::EngineResult),
            Some("do_nothing")
        );
        assert_eq!(
            route(FsmState::Idle, FsmEvent::EngineError),
            Some("do_nothing")
        );
        assert_eq!(
            route(FsmState::Idle, FsmEvent::AudioError),
            Some("do_nothing")
        );
        assert_eq!(route(FsmState::Idle, FsmEvent::Start), Some("not_feasible"));
        assert_eq!(
            route(FsmState::Idle, FsmEvent::Prepare),
            Some("prepare_recognition")
        );
        assert_eq!(
            route(FsmState::Idle, FsmEvent::StopCapture),
            Some("abort_silently")
        );
    }

    #[test]
    fn starting_routes_engine_result_by_audio_data() {
        let mut fsm = RecordingFsm::with_state(FsmState::Starting);
        fsm.execute_transition_and_get_next_state(&FsmEventArgs::new(FsmEvent::EngineResult));
        assert_eq!(fsm.last_call(), Some("not_feasible"));

        let mut args = FsmEventArgs::new(FsmEvent::EngineResult);
        args.audio_data = Some(AudioDataS16::default());
        fsm.execute_transition_and_get_next_state(&args);
        assert_eq!(fsm.last_call(), Some("process_intermediate_result"));
    }

    #[test]
    fn stop_and_audio_are_ignored_while_waiting_for_the_final_result() {
        assert_eq!(
            route(FsmState::WaitingFinalResult, FsmEvent::StopCapture),
            Some("do_nothing")
        );
        assert_eq!(
            route(FsmState::WaitingFinalResult, FsmEvent::AudioData),
            Some("do_nothing")
        );
        assert_eq!(
            route(FsmState::WaitingFinalResult, FsmEvent::EngineResult),
            Some("process_final_result")
        );
        assert_eq!(
            route(FsmState::WaitingFinalResult, FsmEvent::Abort),
            Some("abort_with_error")
        );
    }

    #[test]
    fn audio_routes_depend_on_the_state() {
        assert_eq!(
            route(FsmState::EstimatingEnvironment, FsmEvent::AudioData),
            Some("wait_environment_estimation_completion")
        );
        assert_eq!(
            route(FsmState::WaitingForSpeech, FsmEvent::AudioData),
            Some("detect_user_speech_or_timeout")
        );
        assert_eq!(
            route(FsmState::Recognizing, FsmEvent::AudioData),
            Some("detect_end_of_speech")
        );
        assert_eq!(
            route(FsmState::Recognizing, FsmEvent::StopCapture),
            Some("stop_capture_and_wait_for_result")
        );
        assert_eq!(
            route(FsmState::Preparing, FsmEvent::Start),
            Some("start_recording")
        );
    }

    #[test]
    fn ended_does_nothing_for_every_event() {
        for event in [
            FsmEvent::Abort,
            FsmEvent::Prepare,
            FsmEvent::Start,
            FsmEvent::StopCapture,
            FsmEvent::AudioData,
            FsmEvent::EngineResult,
            FsmEvent::UpdateRecognitionContext,
            FsmEvent::EngineError,
            FsmEvent::AudioError,
        ] {
            assert_eq!(route(FsmState::Ended, event), Some("do_nothing"));
        }
    }

    #[test]
    fn fsm_base_defaults_to_idle() {
        let base = FsmBase::default();
        assert_eq!(base.state, FsmState::Idle);
        assert!(!base.is_dispatching_event);
    }
}
