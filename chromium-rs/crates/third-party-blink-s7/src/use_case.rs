// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/scheduler/main_thread/use_case.h`
//! and `.cc`.
//!
//! `perfetto::StaticString` is `Option<&'static str>` here. `None` is the null
//! value that the C++ returns for `kNone`.

/// `UseCase`: the high-level states that are used to apply different scheduling
/// policies, such as the compositor task queue priority, RAIL mode and task
/// deferral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseCase {
    /// No active use case detected.
    None,
    /// A page is loading, first contentful paint has not been detected, and no
    /// user gesture has been detected.
    EarlyLoading,
    /// A page is loading, first contentful paint has been detected, and no user
    /// gesture has been detected.
    Loading,
    /// A gesture has recently started and the main thread touch listeners are
    /// about to run to find out the gesture type. Only input handling work
    /// should run in this state. This only occurs when touchstart event handlers
    /// are on the critical path, i.e. they are non-passive.
    Touchstart,
    /// A continuous gesture (scroll, pinch) that the compositor thread drives.
    CompositorGesture,
    /// A continuous gesture that the compositor thread drives and the main
    /// thread also observes, for example synchronized scrolling.
    SynchronizedGesture,
    /// A continuous gesture (scroll) that the main thread handles.
    MainThreadGesture,
    /// An unspecified touch gesture that the main thread handles. Since the use
    /// case is not fully known, all work is prioritized equally.
    MainThreadCustomInputHandling,
    /// A discrete input (keypress, click) was detected, and the subsequent paint
    /// is awaited.
    DiscreteInputResponse,
}

impl UseCase {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::DiscreteInputResponse;
}

/// `UseCaseToString`: the name of the use case in traces, or `None` for
/// `kNone`.
pub fn use_case_to_string(use_case: UseCase) -> Option<&'static str> {
    match use_case {
        UseCase::None => None,
        UseCase::CompositorGesture => Some("compositor_gesture"),
        UseCase::MainThreadCustomInputHandling => Some("main_thread_custom_input_handling"),
        UseCase::SynchronizedGesture => Some("synchronized_gesture"),
        UseCase::Touchstart => Some("touchstart"),
        UseCase::EarlyLoading => Some("early_loading"),
        UseCase::Loading => Some("loading"),
        UseCase::MainThreadGesture => Some("main_thread_gesture"),
        UseCase::DiscreteInputResponse => Some("discrete_input_response"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_use_cases() {
        assert_eq!(use_case_to_string(UseCase::None), None);
        assert_eq!(
            use_case_to_string(UseCase::CompositorGesture),
            Some("compositor_gesture")
        );
        assert_eq!(
            use_case_to_string(UseCase::MainThreadCustomInputHandling),
            Some("main_thread_custom_input_handling")
        );
        assert_eq!(
            use_case_to_string(UseCase::SynchronizedGesture),
            Some("synchronized_gesture")
        );
        assert_eq!(use_case_to_string(UseCase::Touchstart), Some("touchstart"));
        assert_eq!(
            use_case_to_string(UseCase::EarlyLoading),
            Some("early_loading")
        );
        assert_eq!(use_case_to_string(UseCase::Loading), Some("loading"));
        assert_eq!(
            use_case_to_string(UseCase::MainThreadGesture),
            Some("main_thread_gesture")
        );
        assert_eq!(
            use_case_to_string(UseCase::DiscreteInputResponse),
            Some("discrete_input_response")
        );
    }

    #[test]
    fn max_value_is_the_last_use_case() {
        assert_eq!(UseCase::MAX_VALUE, UseCase::DiscreteInputResponse);
    }
}
