// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/input/synthetic_gesture.h` and `.cc`.
//!
//! `SyntheticGesture` is the base class of the gestures. A gesture forwards
//! input events to a `SyntheticGestureTarget`. The controller is a type of
//! another slice, so `SyntheticGestureState` takes it as a type parameter `C`.
//! The controller is held with a `Weak`, like the C++ `WeakPtr`.

use crate::synthetic_gesture_params::{InputEventPattern, SyntheticGestureParams};
use crate::synthetic_gesture_target::SyntheticGestureTarget;
use chromium_base::time::TimeTicks;
use std::rc::Weak;

/// `SyntheticGesture::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntheticGestureResult {
    GestureRunning,
    GestureFinished,
    /// The user input parameters of `SyntheticPointerAction` are invalid.
    PointerActionInputInvalid,
    GestureSourceTypeNotImplemented,
    /// The gesture destroyed the dispatching controller.
    GestureAbort,
}

/// The data that every `SyntheticGesture` has, in the base class.
///
/// `C` is the type of the controller that dispatches the gesture.
pub struct SyntheticGestureState<C: ?Sized> {
    /// `None` until the gesture is queued with a controller. Set before
    /// `forward_input_events` is called. A gesture can destroy the hosting
    /// WebContents, for example by a click on the tab close button, so this is
    /// a `Weak` to see that.
    dispatching_controller: Option<Weak<C>>,
    params: Box<dyn SyntheticGestureParams>,
}

impl<C: ?Sized> SyntheticGestureState<C> {
    /// Takes ownership of `params`, like the C++ `unique_ptr` constructor.
    pub fn new(params: Box<dyn SyntheticGestureParams>) -> Self {
        Self {
            dispatching_controller: None,
            params,
        }
    }

    pub fn params(&self) -> &dyn SyntheticGestureParams {
        self.params.as_ref()
    }

    /// `SyntheticGestureBase<ParamType>::params()`. Returns `None` when the
    /// parameters are not of type `P`. The C++ `static_cast` assumes that they
    /// always are.
    pub fn params_as<P: SyntheticGestureParams>(&self) -> Option<&P> {
        self.params.as_any().downcast_ref::<P>()
    }

    /// The non-const `SyntheticGestureBase<ParamType>::params()`. Same rule as
    /// `params_as`.
    pub fn params_as_mut<P: SyntheticGestureParams>(&mut self) -> Option<&mut P> {
        self.params.as_any_mut().downcast_mut::<P>()
    }

    pub fn dispatching_controller(&self) -> Option<&Weak<C>> {
        self.dispatching_controller.as_ref()
    }

    /// `DidQueue()`: called when the gesture is queued with a controller.
    ///
    /// # Panics
    ///
    /// Panics if `controller` no longer refers to a live controller, like the
    /// C++ `CHECK(controller)`.
    pub fn did_queue(&mut self, controller: Weak<C>) {
        assert!(controller.upgrade().is_some(), "CHECK(controller) failed");
        self.dispatching_controller = Some(controller);
    }

    /// `IsFromDevToolsDebugger()`.
    pub fn is_from_devtools_debugger(&self) -> bool {
        self.params.base().from_devtools_debugger
    }

    /// `GetVsyncOffsetMs()`.
    pub fn get_vsync_offset_ms(&self) -> f32 {
        self.params.base().vsync_offset_ms
    }

    /// `InputEventPattern()`.
    pub fn input_event_pattern(&self) -> InputEventPattern {
        self.params.base().input_event_pattern
    }
}

/// The virtual methods of `SyntheticGesture`. `T` is the type of target, and
/// `C` the type of the controller.
pub trait SyntheticGesture<T: SyntheticGestureTarget + ?Sized, C: ?Sized> {
    /// The data of the base class.
    fn state(&self) -> &SyntheticGestureState<C>;

    /// The data of the base class, for changes.
    fn state_mut(&mut self) -> &mut SyntheticGestureState<C>;

    /// Updates the gesture and forwards the events to the platform. The
    /// controller calls this again until it returns `GestureRunning`.
    fn forward_input_events(
        &mut self,
        timestamp: TimeTicks,
        target: &mut T,
    ) -> SyntheticGestureResult;

    /// Runs `callback` once the target has acknowledged the input. The default
    /// runs it at once.
    fn wait_for_target_ack(&self, callback: Box<dyn FnOnce()>, _target: &mut T) {
        callback();
    }

    /// Returns whether the gesture events can be dispatched at a high frequency
    /// (for example at 120Hz) instead of the regular 60Hz. The default is true.
    fn allow_high_frequency_dispatch(&self) -> bool {
        true
    }
}
