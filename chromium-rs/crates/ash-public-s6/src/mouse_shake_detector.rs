// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/accessibility/mouse_locator/mouse_shake_detector.h` and `.cc`.
//!
//! The shake end timer is a `base::OneShotTimer` in the C++ code. Here it is a
//! task posted to the [`TaskQueue`] that the detector is created with, and its
//! [`TaskId`] is kept so that it can be restarted or stopped.
//!
//! The geometry works in `f32`, as the `gfx::Vector2dF` of the C++ code does.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::{PointF, Vector2dF};

/// `MouseShakeDetector::Observer`. Both methods have empty bodies by default,
/// as in the C++ code.
pub trait MouseShakeDetectorObserver {
    /// Called when a shake is detected.
    fn on_mouse_shake_started(&self, _location_in_screen: PointF) {}

    /// Called when the shake stops.
    fn on_mouse_shake_ended(&self) {}
}

/// The window in which reversals must happen, and the longest gap between
/// two events that still continues a stroke.
const ACTIVATION_WINDOW: TimeDelta = TimeDelta::from_millis(1000);
/// The reversals that start a shake.
const REQUIRED_REVERSAL_COUNT: usize = 10;
/// The shake ends when no reversal arrives within this time.
const SHAKE_END_TIMEOUT: TimeDelta = TimeDelta::from_millis(250);
const MINIMUM_STROKE_DISTANCE_SQUARED: f32 = 24.0 * 24.0;
const REVERSAL_CONFIRMATION_DISTANCE_SQUARED: f32 = 8.0 * 8.0;
const INITIAL_DIRECTION_DISTANCE_SQUARED: f32 = 6.0 * 6.0;
const MAXIMUM_REVERSAL_COSINE: f32 = -0.5;

fn vector_between(from: PointF, to: PointF) -> Vector2dF {
    Vector2dF::new(to.x() - from.x(), to.y() - from.y())
}

fn dot_product(a: Vector2dF, b: Vector2dF) -> f32 {
    a.x() * b.x() + a.y() * b.y()
}

fn length_squared(v: Vector2dF) -> f32 {
    v.x() * v.x() + v.y() * v.y()
}

fn length(v: Vector2dF) -> f32 {
    length_squared(v).sqrt()
}

/// `CosineBetween`. The C++ code checks that the magnitude is positive.
///
/// # Panics
///
/// Panics when either vector has zero length, as `CHECK_GT` does.
fn cosine_between(a: Vector2dF, b: Vector2dF) -> f64 {
    let magnitude = f64::from(length(a) * length(b));
    assert!(magnitude > 0.0, "CosineBetween: zero-length vector");
    f64::from(dot_product(a, b)) / magnitude
}

/// A call to an observer, collected while the state is borrowed and made after
/// the borrow ends.
enum Notification {
    Started(PointF),
    Ended,
}

#[derive(Default)]
struct State {
    /// Reversal times collected while not shaking, used to start a shake.
    recent_reversal_times: VecDeque<TimeTicks>,
    /// A stroke runs from `stroke_start` (S) to `stroke_extreme` (E).
    stroke_start: PointF,
    stroke_extreme: PointF,
    last_event_time: TimeTicks,
    stroke_initialized: bool,
    is_shaking: bool,
}

/// `ash::MouseShakeDetector`.
pub struct MouseShakeDetector {
    queue: TaskQueue,
    weak_self: Weak<Self>,
    state: RefCell<State>,
    shake_end_timer: RefCell<Option<TaskId>>,
    observers: ObserverList<dyn MouseShakeDetectorObserver>,
}

impl MouseShakeDetector {
    /// `MouseShakeDetector()`. The shake end timer runs on `queue`.
    pub fn new(queue: &TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            queue: queue.clone(),
            weak_self: weak.clone(),
            state: RefCell::new(State {
                stroke_start: PointF::new(0.0, 0.0),
                stroke_extreme: PointF::new(0.0, 0.0),
                ..State::default()
            }),
            shake_end_timer: RefCell::new(None),
            observers: ObserverList::default(),
        })
    }

    /// Evaluates a cursor position in screen coordinates.
    pub fn process_position(&self, location_in_screen: PointF, event_time: TimeTicks) {
        let mut notifications = Vec::new();
        let timer_action =
            self.process_position_locked(location_in_screen, event_time, &mut notifications);
        self.apply_timer_action(timer_action);
        for notification in notifications {
            self.notify(notification);
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn MouseShakeDetectorObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn MouseShakeDetectorObserver>) {
        self.observers.remove(observer);
    }

    /// `is_shaking()`.
    pub fn is_shaking(&self) -> bool {
        self.state.borrow().is_shaking
    }

    /// Runs the state machine for one position. Observer calls are appended to
    /// `notifications`, to be made after the state is no longer borrowed. The
    /// returned value is the change to the shake end timer.
    fn process_position_locked(
        &self,
        location_in_screen: PointF,
        event_time: TimeTicks,
        notifications: &mut Vec<Notification>,
    ) -> TimerAction {
        let mut state = self.state.borrow_mut();
        let mut timer_action = TimerAction::None;
        if !state.stroke_initialized {
            Self::initialize_stroke(&mut state, location_in_screen, event_time);
            return timer_action;
        }
        // Never connect geometry across a long gap between events; by then every
        // recorded reversal has also aged out. The next event establishes a fresh
        // stroke anchor.
        if event_time - state.last_event_time > ACTIVATION_WINDOW {
            Self::reset(&mut state, &mut timer_action, notifications);
            Self::initialize_stroke(&mut state, location_in_screen, event_time);
            return timer_action;
        }
        state.last_event_time = event_time;
        Self::prune_old_reversals(&mut state, event_time);
        let stroke_direction = vector_between(state.stroke_start, state.stroke_extreme);
        if length_squared(stroke_direction) < INITIAL_DIRECTION_DISTANCE_SQUARED {
            let candidate_direction = vector_between(state.stroke_start, location_in_screen);
            if length_squared(candidate_direction) >= INITIAL_DIRECTION_DISTANCE_SQUARED {
                state.stroke_extreme = location_in_screen;
            }
            return timer_action;
        }
        let movement_from_extreme = vector_between(state.stroke_extreme, location_in_screen);
        // Positive projection means the pointer is still progressing along the same
        // stroke. Use the whole start-to-extreme chord as the stable direction.
        let forward_projection = f64::from(dot_product(stroke_direction, movement_from_extreme));
        if forward_projection > 0.0 {
            state.stroke_extreme = location_in_screen;
            return timer_action;
        }
        if length_squared(movement_from_extreme) < REVERSAL_CONFIRMATION_DISTANCE_SQUARED {
            return timer_action;
        }
        // Any significant non-forward turn begins new geometry at the old extreme.
        let previous_extreme = state.stroke_extreme;
        state.stroke_start = previous_extreme;
        state.stroke_extreme = location_in_screen;
        let direction_reversed = cosine_between(stroke_direction, movement_from_extreme)
            <= f64::from(MAXIMUM_REVERSAL_COSINE);
        let completed_stroke = length_squared(stroke_direction) >= MINIMUM_STROKE_DISTANCE_SQUARED;
        if !direction_reversed || !completed_stroke {
            return timer_action;
        }
        Self::on_reversal(
            &mut state,
            location_in_screen,
            event_time,
            &mut timer_action,
            notifications,
        );
        timer_action
    }

    /// `InitializeStroke`.
    fn initialize_stroke(state: &mut State, location_in_screen: PointF, event_time: TimeTicks) {
        state.stroke_initialized = true;
        state.stroke_start = location_in_screen;
        state.stroke_extreme = location_in_screen;
        state.last_event_time = event_time;
    }

    /// `PruneOldReversals`: drops the reversals that have aged out.
    fn prune_old_reversals(state: &mut State, event_time: TimeTicks) {
        while let Some(front) = state.recent_reversal_times.front() {
            if event_time - *front <= ACTIVATION_WINDOW {
                break;
            }
            state.recent_reversal_times.pop_front();
        }
    }

    /// `OnReversal`: records a confirmed reversal. While shaking, it postpones
    /// the end of the shake. Otherwise it starts the shake once enough
    /// reversals have been recorded.
    fn on_reversal(
        state: &mut State,
        location_in_screen: PointF,
        event_time: TimeTicks,
        timer_action: &mut TimerAction,
        notifications: &mut Vec<Notification>,
    ) {
        // While shaking, every reversal postpones the end of the shake.
        if state.is_shaking {
            *timer_action = TimerAction::Reset;
            return;
        }
        state.recent_reversal_times.push_back(event_time);
        if state.recent_reversal_times.len() < REQUIRED_REVERSAL_COUNT {
            return;
        }
        state.recent_reversal_times.clear();
        state.is_shaking = true;
        *timer_action = TimerAction::Start;
        notifications.push(Notification::Started(location_in_screen));
    }

    /// `Reset`: clears all tracking state, ending the shake if one is in
    /// progress.
    fn reset(
        state: &mut State,
        timer_action: &mut TimerAction,
        notifications: &mut Vec<Notification>,
    ) {
        state.recent_reversal_times.clear();
        state.stroke_start = PointF::new(0.0, 0.0);
        state.stroke_extreme = PointF::new(0.0, 0.0);
        state.last_event_time = TimeTicks::default();
        state.stroke_initialized = false;
        *timer_action = TimerAction::Stop;
        if !state.is_shaking {
            return;
        }
        state.is_shaking = false;
        notifications.push(Notification::Ended);
    }

    /// Applies the timer change that the state machine asked for. Timer state
    /// is kept apart from the state, so this runs without a borrow of it.
    fn apply_timer_action(&self, action: TimerAction) {
        match action {
            TimerAction::None => {}
            TimerAction::Start => {
                self.stop_timer();
                self.start_timer();
            }
            TimerAction::Reset => {
                // `OneShotTimer::Reset` restarts the timer with its delay from now.
                self.stop_timer();
                self.start_timer();
            }
            TimerAction::Stop => self.stop_timer(),
        }
    }

    /// Posts the shake end timer task, which calls `on_shake_end_timer_fired`.
    fn start_timer(&self) {
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(SHAKE_END_TIMEOUT, move || {
            if let Some(detector) = weak.upgrade() {
                detector.on_shake_end_timer_fired();
            }
        });
        *self.shake_end_timer.borrow_mut() = Some(id);
    }

    /// Cancels the shake end timer, if it is running.
    fn stop_timer(&self) {
        let id = self.shake_end_timer.borrow_mut().take();
        if let Some(id) = id {
            // Dropped after the borrow ends, since dropping can use the queue.
            let _cancelled = self.queue.cancel(id);
        }
    }

    /// `OnShakeEndTimerFired`: rearms from scratch. A new shake needs a full set of
    /// fresh reversals.
    fn on_shake_end_timer_fired(&self) {
        // The task has run, so the timer is no longer pending.
        self.shake_end_timer.borrow_mut().take();
        let mut notifications = Vec::new();
        let mut timer_action = TimerAction::None;
        {
            let mut state = self.state.borrow_mut();
            assert!(state.is_shaking, "OnShakeEndTimerFired: not shaking");
            Self::reset(&mut state, &mut timer_action, &mut notifications);
        }
        // Reset stops the timer, which is already stopped.
        for notification in notifications {
            self.notify(notification);
        }
    }

    fn notify(&self, notification: Notification) {
        match notification {
            Notification::Started(location) => self
                .observers
                .notify(|observer| observer.on_mouse_shake_started(location)),
            Notification::Ended => self
                .observers
                .notify(|observer| observer.on_mouse_shake_ended()),
        }
    }
}

/// What the state machine asks of the shake end timer.
#[derive(Clone, Copy)]
enum TimerAction {
    None,
    Start,
    Reset,
    Stop,
}

impl Drop for MouseShakeDetector {
    fn drop(&mut self) {
        // `ObserverList<Observer, /*check_empty=*/true>` checks this in its destructor.
        assert!(
            self.observers.is_empty(),
            "MouseShakeDetector destroyed while it has observers"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const STEP_TIME: TimeDelta = TimeDelta::from_millis(5);
    const STEP_DISTANCE: f32 = 5.0;
    const STROKE_DISTANCE: f32 = 30.0;

    #[derive(Default)]
    struct TestObserver {
        started_count: Cell<i32>,
        ended_count: Cell<i32>,
        last_started_location: Cell<PointF>,
    }

    impl MouseShakeDetectorObserver for TestObserver {
        fn on_mouse_shake_started(&self, location_in_screen: PointF) {
            self.started_count.set(self.started_count.get() + 1);
            self.last_started_location.set(location_in_screen);
        }
        fn on_mouse_shake_ended(&self) {
            self.ended_count.set(self.ended_count.get() + 1);
        }
    }

    /// The fixture of `MouseShakeDetectorTest`: a mock clock, a detector and
    /// an observer that is observed for the life of the test.
    struct Fixture {
        queue: TaskQueue,
        now: TimeTicks,
        detector: Rc<MouseShakeDetector>,
        observer: Rc<TestObserver>,
        observer_handle: Rc<dyn MouseShakeDetectorObserver>,
        position: PointF,
        direction: f32,
        shaking_started: bool,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let detector = MouseShakeDetector::new(&queue);
            let observer = Rc::new(TestObserver::default());
            let observer_handle: Rc<dyn MouseShakeDetectorObserver> = observer.clone();
            detector.add_observer(&observer_handle);
            Self {
                queue,
                now: TimeTicks::default(),
                detector,
                observer,
                observer_handle,
                position: PointF::new(100.0, 100.0),
                direction: 1.0,
                shaking_started: false,
            }
        }

        /// `MoveTo`: advances the mock clock by `time_step`, then moves.
        fn move_to(&mut self, location: PointF, time_step: TimeDelta) {
            self.queue.fast_forward_by(time_step);
            self.now = self.now + time_step;
            self.detector.process_position(location, self.now);
        }

        fn fast_forward(&mut self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
            self.now = self.now + delta;
        }

        /// `Shake`: shakes horizontally, continuing from the previous call, so
        /// that the detector confirms `reversal_count` more reversals.
        fn shake(&mut self, reversal_count: i32, time_step: TimeDelta, step_distance: f32) {
            let mut strokes = reversal_count;
            if !self.shaking_started {
                // Anchor plus one initial forward stroke, which is not a reversal.
                self.detector.process_position(self.position, self.now);
                self.shaking_started = true;
                strokes += 1;
            }
            for _ in 0..strokes {
                let mut distance_moved = 0.0f32;
                while distance_moved < STROKE_DISTANCE {
                    let step = step_distance.min(STROKE_DISTANCE - distance_moved);
                    self.position
                        .set_x(self.position.x() + self.direction * step);
                    distance_moved += step;
                    self.move_to(self.position, time_step);
                }
                self.direction = -self.direction;
            }
        }

        fn shake_default(&mut self, reversal_count: i32) {
            self.shake(reversal_count, STEP_TIME, STEP_DISTANCE);
        }

        fn started(&self) -> i32 {
            self.observer.started_count.get()
        }

        fn ended(&self) -> i32 {
            self.observer.ended_count.get()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.detector.remove_observer(&self.observer_handle);
        }
    }

    #[test]
    fn polling_rate_invariance_1000hz() {
        let mut f = Fixture::new();
        f.shake(10, TimeDelta::from_millis(1), 2.0);
        assert_eq!(f.started(), 1);
        assert!(f.detector.is_shaking());
    }

    #[test]
    fn polling_rate_invariance_125hz() {
        let mut f = Fixture::new();
        f.shake(10, TimeDelta::from_millis(8), 10.0);
        assert_eq!(f.started(), 1);
        assert!(f.detector.is_shaking());
    }

    #[test]
    fn nine_reversals_do_not_start_shake() {
        let mut f = Fixture::new();
        f.shake_default(9);
        assert_eq!(f.started(), 0);
        assert!(!f.detector.is_shaking());
        f.shake_default(1);
        assert_eq!(f.started(), 1);
    }

    #[test]
    fn reject_diagonal_sweeping() {
        let mut f = Fixture::new();
        let mut position = PointF::new(50.0, 50.0);
        f.detector.process_position(position, f.now);
        for _ in 0..100 {
            position.offset(5.0, 5.0);
            f.move_to(position, TimeDelta::from_millis(10));
        }
        assert_eq!(f.started(), 0);
    }

    #[test]
    fn reject_circular_motion() {
        let mut f = Fixture::new();
        let radius = 25.0f32;
        let center = PointF::new(200.0, 200.0);
        for step in 0..120 {
            let angle = (2.0 * std::f32::consts::PI * step as f32) / 40.0;
            f.move_to(
                PointF::new(
                    center.x() + radius * angle.cos(),
                    center.y() + radius * angle.sin(),
                ),
                TimeDelta::from_millis(10),
            );
        }
        assert_eq!(f.started(), 0);
    }

    #[test]
    fn stale_reversals_are_pruned() {
        let mut f = Fixture::new();
        f.shake_default(8);
        f.fast_forward(TimeDelta::from_millis(1100));
        // 8 + 3 would start a shake if the stale reversals were kept. The first
        // stroke after the pause only re-anchors, so it is not a reversal.
        f.shake_default(4);
        assert_eq!(f.started(), 0);
    }

    #[test]
    fn shake_ends_when_reversals_stop() {
        let mut f = Fixture::new();
        f.shake_default(10);
        assert_eq!(f.started(), 1);
        // The tail of the 10th stroke already used ~20ms of the timeout.
        f.fast_forward(SHAKE_END_TIMEOUT - TimeDelta::from_millis(50));
        assert_eq!(f.ended(), 0);
        assert!(f.detector.is_shaking());
        f.fast_forward(TimeDelta::from_millis(50));
        assert_eq!(f.ended(), 1);
        assert!(!f.detector.is_shaking());
    }

    #[test]
    fn continued_shake_postpones_end() {
        let mut f = Fixture::new();
        f.shake_default(10);
        assert_eq!(f.started(), 1);
        // ~1.2s of continued shaking, far longer than the timeout.
        f.shake_default(40);
        assert_eq!(f.started(), 1);
        assert_eq!(f.ended(), 0);
        assert!(f.detector.is_shaking());
        f.fast_forward(TimeDelta::from_secs(1));
        assert_eq!(f.started(), 1);
        assert_eq!(f.ended(), 1);
    }

    #[test]
    fn slow_reversals_do_not_sustain_shake() {
        let mut f = Fixture::new();
        f.shake_default(10);
        assert_eq!(f.started(), 1);
        // The next reversal is confirmed on the 2nd step of the stroke, ~320ms
        // after the previous one with 150ms steps, so the shake has already ended.
        f.shake(1, TimeDelta::from_millis(150), STEP_DISTANCE);
        assert_eq!(f.ended(), 1);
    }

    #[test]
    fn new_shake_after_end_needs_full_reversals() {
        let mut f = Fixture::new();
        f.shake_default(10);
        f.fast_forward(TimeDelta::from_millis(300));
        assert_eq!(f.ended(), 1);
        // Ending the shake resets the stroke, so the first stroke only re-anchors
        // and the next 9 are reversals.
        f.shake_default(10);
        assert_eq!(f.started(), 1);
        f.shake_default(1);
        assert_eq!(f.started(), 2);
        assert!(f.detector.is_shaking());
    }
}
