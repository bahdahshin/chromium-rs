// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/session_inactivity_detector.h` and `.cc`.
//!
//! The detector observes a [`SessionController`] and calls its timeout callback
//! when the session has been inactive for `timeout`. The timer runs on a
//! [`TaskQueue`], which plays the role of the sequence of `base::OneShotTimer`.
//!
//! Differences from the C++:
//! - The controller is held as an `Rc`, because the detector must remove itself
//!   as an observer when the session finishes, and it needs the handle for that.
//! - The C++ reads the feature parameters from the global feature list on each
//!   use. Here they are read once, from the `FeatureList` passed to the
//!   constructor.
//! - The detector is created as an `Rc` and observes the controller at once, as
//!   `base::ScopedObservation::Observe` does in the C++ constructor.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s18::ttc_core_features::SESSION_INACTIVITY_AUDIO_ENERGY_THRESHOLD;
use chrome_browser_s18::ttc_core_features::SESSION_INACTIVITY_TIMEOUT;
use chrome_browser_s18::ttc_core_states::SessionLifecycle;
use chrome_browser_s27::session_controller::{SessionController, SessionControllerObserver};
use chromium_base::feature::FeatureList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::value::Dict;

/// `ttc::SessionInactivityDetector`.
pub struct SessionInactivityDetector<C: SessionController<ToolResponse = R>, R> {
    this: Weak<Self>,
    controller: Rc<C>,
    queue: TaskQueue,
    timeout_callback: Option<Rc<dyn Fn()>>,
    timeout: TimeDelta,
    audio_energy_threshold: f64,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    /// Whether the detector is still an observer of the controller.
    observing: bool,
    /// The pending inactivity timer, if running.
    inactivity_timer: Option<TaskId>,
    last_audio_reset_time: TimeTicks,
    is_model_turn_in_progress: bool,
}

impl<C, R> SessionInactivityDetector<C, R>
where
    C: SessionController<ToolResponse = R> + 'static,
    R: 'static,
{
    /// `SessionInactivityDetector(controller, timeout_callback, timeout)`.
    pub fn new(
        controller: Rc<C>,
        queue: TaskQueue,
        timeout_callback: Option<Rc<dyn Fn()>>,
        timeout: TimeDelta,
        features: &FeatureList,
    ) -> Rc<Self> {
        let detector = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            controller: Rc::clone(&controller),
            queue,
            timeout_callback,
            timeout,
            audio_energy_threshold: SESSION_INACTIVITY_AUDIO_ENERGY_THRESHOLD.get(features),
            state: RefCell::new(State::default()),
        });
        detector.state.borrow_mut().observing = true;
        let observer: Rc<dyn SessionControllerObserver<ToolResponse = R>> = detector.clone();
        controller.add_observer(&observer);
        detector
    }

    /// `SessionInactivityDetector(controller, timeout_callback)`: the timeout is
    /// the `kSessionInactivityTimeout` feature parameter.
    pub fn with_feature_timeout(
        controller: Rc<C>,
        queue: TaskQueue,
        timeout_callback: Option<Rc<dyn Fn()>>,
        features: &FeatureList,
    ) -> Rc<Self> {
        let timeout = SESSION_INACTIVITY_TIMEOUT.get(features);
        Self::new(controller, queue, timeout_callback, timeout, features)
    }

    /// `ResetTimer()`: restarts the inactivity timer, unless a model turn is in
    /// progress or the detector no longer observes the controller.
    pub fn reset_timer(&self) {
        let (in_progress, observing) = {
            let state = self.state.borrow();
            (state.is_model_turn_in_progress, state.observing)
        };
        if in_progress || !observing {
            return;
        }
        let weak = self.this.clone();
        let id = self.queue.post_delayed(self.timeout, move || {
            if let Some(detector) = weak.upgrade() {
                detector.on_timeout();
            }
        });
        let previous = self.state.borrow_mut().inactivity_timer.replace(id);
        // Cancelled after the borrow ends: the task has no side effects on
        // this detector, but the queue may run other code when it is dropped.
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `base::OneShotTimer::Stop()`.
    fn stop_timer(&self) {
        let previous = self.state.borrow_mut().inactivity_timer.take();
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `OnTimeout()`.
    fn on_timeout(&self) {
        // Cloned out so that the callback may borrow the detector again.
        let callback = self.timeout_callback.clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// Whether the detector is observing its controller.
    pub fn is_observing(&self) -> bool {
        self.state.borrow().observing
    }

    /// `ScopedObservation::Reset()`, which removes the observation.
    fn reset_observation(&self) {
        let was_observing = std::mem::replace(&mut self.state.borrow_mut().observing, false);
        if was_observing {
            if let Some(this) = self.this.upgrade() {
                let observer: Rc<dyn SessionControllerObserver<ToolResponse = R>> = this;
                self.controller.remove_observer(&observer);
            }
        }
    }
}

impl<C, R> SessionControllerObserver for SessionInactivityDetector<C, R>
where
    C: SessionController<ToolResponse = R> + 'static,
    R: 'static,
{
    type ToolResponse = R;

    fn on_session_lifecycle_changed(&self, lifecycle: SessionLifecycle) {
        if lifecycle == SessionLifecycle::Finished {
            self.stop_timer();
            self.reset_observation();
        } else {
            self.reset_timer();
        }
    }

    fn on_model_turn_started(&self) {
        self.state.borrow_mut().is_model_turn_in_progress = true;
        self.stop_timer();
    }

    fn on_model_turn_complete(&self) {
        self.state.borrow_mut().is_model_turn_in_progress = false;
        self.reset_timer();
    }

    fn on_model_interrupted(&self) {
        self.state.borrow_mut().is_model_turn_in_progress = false;
        self.reset_timer();
    }

    fn on_input_transcription(&self, _text: &str) {
        let in_progress = self.state.borrow().is_model_turn_in_progress;
        if !in_progress {
            self.reset_timer();
        }
    }

    fn on_user_audio_level_update(&self, audio_level: f32) {
        if self.state.borrow().is_model_turn_in_progress {
            return;
        }
        if f64::from(audio_level) >= self.audio_energy_threshold {
            let now = self.queue.now_ticks();
            let reset = {
                let mut state = self.state.borrow_mut();
                if now - state.last_audio_reset_time >= TimeDelta::from_secs(1) {
                    state.last_audio_reset_time = now;
                    true
                } else {
                    false
                }
            };
            if reset {
                self.reset_timer();
            }
        }
    }

    fn on_tool_execution_completed(&self, _tool_name: &str, _arguments: &Dict, _response: &R) {
        let in_progress = self.state.borrow().is_model_turn_in_progress;
        if !in_progress {
            self.reset_timer();
        }
    }
}
