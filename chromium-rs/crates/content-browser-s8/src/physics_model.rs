// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/navigation_transitions/physics_model.{h,cc}`.
//!
//! The model works in normalized viewport space and takes and returns physical
//! pixel values. Spring and drag-curve calculations use `f32`, as the C++ does.

use std::collections::VecDeque;
use std::f32::consts::PI;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The tolerance value for which two floats are considered equal.
const FLOAT_TOLERANCE: f32 = 0.001;

/// Used to replace NaN and Inf.
const INVALID_VELOCITY: f32 = 999.0;

/// Determines when the spring is stabilized.
const SPRING_RESPONSE: i32 = 708;

/// How much the spring overshoots. Smaller the value, more bouncy the spring.
const SPRING_DAMPING_RATIO: f32 = 0.81;

/// The size of the spring location history.
const SPRING_HISTORY_SIZE: usize = 10;

/// A spring is considered at rest if it has used at least
/// `SPRING_AT_REST_THRESHOLD * SPRING_HISTORY_SIZE` amount of energy.
const SPRING_AT_REST_THRESHOLD: i32 = 10;

/// The size of the touch points kept by `PhysicsModel`.
const PHYSICS_MODEL_HISTORY_SIZE: usize = 10;

/// `std::max(a, b)` of C++, which returns `a` when the two compare equal or
/// when either is NaN.
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min(a, b)` of C++, which returns `a` when the two compare equal or
/// when either is NaN.
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `base::IsApproximatelyEqual`.
fn is_approximately_equal(lhs: f32, rhs: f32, tolerance: f32) -> bool {
    (rhs - lhs).abs() <= tolerance
}

fn is_valid_velocity(velocity: f32) -> bool {
    !is_approximately_equal(velocity, INVALID_VELOCITY, FLOAT_TOLERANCE)
}

/// `base::TimeDelta::InMillisecondsF()`.
fn in_milliseconds_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}

/// Solves `positions` = `slope` * `timestamps` + displacement (not calculated).
/// Returns the slope, or `INVALID_VELOCITY` when it cannot be solved.
fn solve_least_square(timestamps: &[f32], positions: &[f32]) -> f32 {
    assert_eq!(timestamps.len(), positions.len());

    let num_pts = timestamps.len();
    if num_pts <= 1 {
        return INVALID_VELOCITY;
    }

    let mut sum_timestamps: f32 = 0.0;
    let mut sum_positions: f32 = 0.0;
    let mut sum_times_positions: f32 = 0.0;
    let mut sum_timestamps_sq: f32 = 0.0;

    for (&t, &p) in timestamps.iter().zip(positions.iter()) {
        sum_timestamps += t;
        sum_positions += p;
        sum_times_positions += t * p;
        sum_timestamps_sq += t * t;
    }

    let n = num_pts as f32;
    let denominator = sum_timestamps_sq - sum_timestamps * sum_timestamps / n;
    if is_approximately_equal(denominator, 0.0, FLOAT_TOLERANCE) {
        INVALID_VELOCITY
    } else {
        (sum_times_positions - sum_timestamps * sum_positions / n) / denominator
    }
}

#[derive(Clone, Copy, Debug)]
struct SpringPosition {
    /// Calculated offset of the spring's position w.r.t. its equilibrium.
    equilibrium_offset_viewport: f32,
    /// The amount of time delta since the spring is released.
    timestamp: TimeDelta,
    /// If the spring is at rest then it won't bounce anymore.
    at_rest: bool,
}

/// A damped spring model. Internal to `PhysicsModel`.
struct Spring {
    /// Intrinsic properties of the spring.
    damping_ratio: f32,
    device_scale_factor: f32,
    undamped_natural_frequency: f32,
    damped_natural_frequency: f32,

    /// The initial velocity might not be zero: to ensure the smooth animation
    /// hand-off from spring A to spring B, B's initial velocity is set to A's
    /// terminal velocity.
    initial_velocity: f32,

    /// The last few positions of the spring. Used to interpolate the velocity.
    spring_position_history: VecDeque<SpringPosition>,
}

impl Spring {
    fn new(frequency_response: i32, damping_ratio: f32, device_scaling_factor: f32) -> Self {
        let mass: f32 = 1.0;
        // `std::pow(float, int)` returns a double in C++, and the product with
        // the float mass is rounded back to a float.
        let base = 2.0 * PI / frequency_response as f32;
        let stiffness = ((base as f64).powi(2) * mass as f64) as f32;
        let undamped_natural_frequency = (stiffness / mass).sqrt();
        let damped_natural_frequency = (undamped_natural_frequency as f64
            * (1.0 - (damping_ratio as f64).powi(2)).abs().sqrt())
            as f32;
        // `damped_natural_frequency` is used as a denominator. It shouldn't be zero.
        assert!(!is_approximately_equal(
            damped_natural_frequency,
            0.0,
            FLOAT_TOLERANCE
        ));
        assert!(!is_approximately_equal(
            device_scaling_factor,
            0.0,
            FLOAT_TOLERANCE
        ));
        Self {
            damping_ratio,
            device_scale_factor: device_scaling_factor,
            undamped_natural_frequency,
            damped_natural_frequency,
            initial_velocity: 0.0,
            spring_position_history: VecDeque::new(),
        }
    }

    fn get_position(&mut self, start_offset: f32, time: TimeDelta) -> SpringPosition {
        // The general solution to a damped oscillator.
        let a = self.undamped_natural_frequency * self.damping_ratio;
        let c = (self.initial_velocity + a * start_offset) / self.damped_natural_frequency;
        let ms = in_milliseconds_f(time) as f32;
        let offset = (-a * ms).exp()
            * (c * (self.damped_natural_frequency * ms).sin()
                + start_offset * (self.damped_natural_frequency * ms).cos());

        self.spring_position_history.push_back(SpringPosition {
            equilibrium_offset_viewport: offset,
            timestamp: time,
            at_rest: false,
        });

        if self.spring_position_history.len() > SPRING_HISTORY_SIZE {
            self.spring_position_history.pop_front();
            let mut energy: f32 = 0.0;
            for p in &self.spring_position_history {
                // Energy is proportional to the square of the amplitude.
                energy += p.equilibrium_offset_viewport * p.equilibrium_offset_viewport;
            }
            // If the spring has used `SPRING_AT_REST_THRESHOLD *
            // SPRING_HISTORY_SIZE` amount of energy in the last
            // `SPRING_HISTORY_SIZE` locations, consider it is at rest.
            let threshold = (SPRING_AT_REST_THRESHOLD * SPRING_HISTORY_SIZE as i32) as f32;
            if let Some(last) = self.spring_position_history.back_mut() {
                last.at_rest |= energy < threshold;
            }
        }

        // Less than 1 pixel from its equilibrium.
        let at_rest_threshold = 1.0 / self.device_scale_factor;
        if let Some(last) = self.spring_position_history.back_mut() {
            last.at_rest |= offset <= at_rest_threshold;
        }

        self.spring_position_history
            .back()
            .copied()
            .unwrap_or(SpringPosition {
                equilibrium_offset_viewport: offset,
                timestamp: time,
                at_rest: false,
            })
    }

    fn compute_velocity(&self) -> f32 {
        let timestamps: Vec<f32> = self
            .spring_position_history
            .iter()
            .map(|p| in_milliseconds_f(p.timestamp) as f32)
            .collect();
        let positions: Vec<f32> = self
            .spring_position_history
            .iter()
            .map(|p| p.equilibrium_offset_viewport)
            .collect();
        solve_least_square(&timestamps, &positions)
    }

    fn initial_velocity(&self) -> f32 {
        self.initial_velocity
    }

    fn set_initial_velocity(&mut self, velocity: f32) {
        self.initial_velocity = velocity;
    }
}

/// The calculated layer offsets by this physics model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Result {
    /// The calculated offsets for the foreground and background layers. They
    /// are physical pixel values.
    pub foreground_offset_physical: f32,
    pub background_offset_physical: f32,
    /// Set to true when the invoke animation or cancel animation has finished.
    pub done: bool,
}

/// Reasons to switch to a different spring model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchSpringReason {
    /// Switch to `Cancel` because the user lifts the finger and signals to not
    /// start the navigation.
    GestureCancelled = 0,
    /// Switch to `CommitPending` because the user lifts the finger and signals
    /// to start the navigation.
    GestureInvoked,
    /// Switch to `CommitPending` because the user lifts the finger but the
    /// navigation does not start. The navigation is waiting for the renderer to
    /// run the BeforeUnload handler to start.
    BeforeUnloadDispatched,
    /// Switch to `Cancel` because the BeforeUnload dialog is shown.
    BeforeUnloadShown,
    /// Switch to `CommitPending` because the renderer has acked to proceed the
    /// navigation, in response to the BeforeUnload message.
    BeforeUnloadAckProceed,
    /// Switch to `Cancel` because the navigation is cancelled before it starts.
    CancelledBeforeStart,
}

/// Tracks the current state of the navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavigationState {
    NotStarted = 0,
    /// The browser has asked the renderer to run the BeforeUnload handler.
    BeforeUnloadDispatched,
    /// The browser has shown a BeforeUnload dialog.
    BeforeUnloadShown,
    /// The renderer has acked the BeforeUnload message and to start the
    /// navigation.
    BeforeUnloadAckedProceed,
    /// The navigation has started, WITHOUT a BeforeUnload handler.
    Started,
    /// The navigation has committed in the browser.
    Committed,
    /// The navigation is cancelled.
    Cancelled,
}

/// The "state" of the physics model: which model drives the animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Driver {
    DragCurve = 0,
    SpringCommitPending,
    SpringInvoke,
    SpringCancel,
}

/// The animation model that drives the animations for session history
/// navigations.
pub struct PhysicsModel {
    viewport_width: f32,
    /// Used to convert the physical sizes into CSS/viewport sizes.
    device_scale_factor: f32,
    navigation_state: NavigationState,
    /// The physics model always starts with the drag curve.
    animation_driver: Driver,
    spring_commit_pending: Spring,
    spring_invoke: Spring,
    spring_cancel: Spring,
    /// Wallclock.
    last_request_animation_frame: TimeTicks,
    /// Used to "speed up" the animation on `spring_commit_pending` when the
    /// invoke animation is ready to play.
    commit_pending_acceleration_start: TimeTicks,
    /// Wallclock.
    animation_start_time: TimeTicks,
    animation_start_offset_viewport: f32,
    /// Measured with respect to the left edge of the device.
    foreground_offset_viewport: f32,
    foreground_has_reached_target_commit_pending: bool,
    /// Records the last few touch events, used to interpolate the velocity.
    touch_points_history: VecDeque<TouchEvent>,
}

#[derive(Clone, Copy, Debug)]
struct TouchEvent {
    position_viewport: f32,
    timestamp: TimeTicks,
}

impl PhysicsModel {
    /// The live page of the current content will stop at 85% of the screen
    /// width while waiting for the navigation to the new page to commit.
    pub const TARGET_COMMIT_PENDING_RATIO: f32 = 0.85;

    /// Initially the screenshot is placed at (-0.25W, 0) with respect to the
    /// viewport.
    pub const SCREENSHOT_INITIAL_POSITION_RATIO: f32 = -0.25;

    pub fn new(screen_width_physical: i32, device_scale_factor: f32) -> Self {
        Self {
            viewport_width: screen_width_physical as f32 / device_scale_factor,
            device_scale_factor,
            navigation_state: NavigationState::NotStarted,
            animation_driver: Driver::DragCurve,
            spring_commit_pending: Spring::new(
                SPRING_RESPONSE,
                SPRING_DAMPING_RATIO,
                device_scale_factor,
            ),
            spring_invoke: Spring::new(200, 0.95, device_scale_factor),
            spring_cancel: Spring::new(200, 0.9, device_scale_factor),
            last_request_animation_frame: TimeTicks::default(),
            commit_pending_acceleration_start: TimeTicks::default(),
            animation_start_time: TimeTicks::default(),
            animation_start_offset_viewport: 0.0,
            foreground_offset_viewport: 0.0,
            foreground_has_reached_target_commit_pending: false,
            touch_points_history: VecDeque::new(),
        }
    }

    /// Called when a frame is requested at `request_animation_frame`. Uses the
    /// corresponding spring models to calculate the layers' positions.
    pub fn on_animate(&mut self, request_animation_frame: TimeTicks) -> Result {
        // `commit_pending_acceleration_start` needs to be recorded before we
        // switch to the next driver.
        self.record_commit_pending_acceleration_start_if_needed(request_animation_frame);

        self.advance_to_next_animation_driver(request_animation_frame);

        let raf_since_start =
            self.calculate_request_animation_frame_since_start(request_animation_frame);

        let vw = self.viewport_width;
        // Ask the animation driver for the offset of the next frame.
        let spring_position = match self.animation_driver {
            Driver::SpringCommitPending => {
                let pos = self.spring_commit_pending.get_position(
                    vw * Self::TARGET_COMMIT_PENDING_RATIO - self.animation_start_offset_viewport,
                    raf_since_start,
                );
                // Prevent overshoot the right edge.
                self.foreground_offset_viewport = cpp_min(
                    vw,
                    vw * Self::TARGET_COMMIT_PENDING_RATIO - pos.equilibrium_offset_viewport,
                );
                // The commit-pending spring can also overshoot the left edge.
                self.foreground_offset_viewport = cpp_max(0.0, self.foreground_offset_viewport);
                pos
            }
            Driver::SpringInvoke => {
                let pos = self
                    .spring_invoke
                    .get_position(vw - self.animation_start_offset_viewport, raf_since_start);
                // Prevent overshoot the right edge.
                self.foreground_offset_viewport = cpp_min(vw, vw - pos.equilibrium_offset_viewport);
                // The invoke spring can also overshoot the left edge.
                self.foreground_offset_viewport = cpp_max(0.0, self.foreground_offset_viewport);
                pos
            }
            Driver::SpringCancel => {
                let pos = self
                    .spring_cancel
                    .get_position(self.animation_start_offset_viewport, raf_since_start);
                // Prevent overshoot the left edge.
                self.foreground_offset_viewport = cpp_max(pos.equilibrium_offset_viewport, 0.0);
                // The cancel spring can also overshoot the right edge.
                self.foreground_offset_viewport = cpp_min(vw, self.foreground_offset_viewport);
                pos
            }
            Driver::DragCurve => {
                unreachable!("OnAnimate() is not called while the drag curve drives")
            }
        };

        self.foreground_has_reached_target_commit_pending |=
            self.foreground_offset_viewport >= Self::TARGET_COMMIT_PENDING_RATIO * vw;

        self.last_request_animation_frame = request_animation_frame;

        Result {
            foreground_offset_physical: (self.foreground_offset_viewport
                * self.device_scale_factor)
                .round(),
            background_offset_physical: (self
                .foreground_to_background_offset(self.foreground_offset_viewport)
                * self.device_scale_factor)
                .round(),
            // Done only if we have finished playing the terminal animations.
            done: spring_position.at_rest
                && (self.animation_driver == Driver::SpringInvoke
                    || self.animation_driver == Driver::SpringCancel),
        }
    }

    /// Called when the user swipes the finger across the screen. Uses
    /// `finger_drag_curve()` to calculate the layers' positions.
    /// `movement_physical` is the delta pixels since the last user gesture, so
    /// it can be positive or negative.
    pub fn on_gesture_progressed(
        &mut self,
        movement_physical: f32,
        timestamp: TimeTicks,
    ) -> Result {
        assert_eq!(self.animation_driver, Driver::DragCurve);
        let movement_viewport = movement_physical / self.device_scale_factor;

        self.foreground_offset_viewport = cpp_max(0.0, self.finger_drag_curve(movement_viewport));
        self.touch_points_history.push_back(TouchEvent {
            position_viewport: self.foreground_offset_viewport,
            timestamp,
        });
        if self.touch_points_history.len() > PHYSICS_MODEL_HISTORY_SIZE {
            self.touch_points_history.pop_front();
        }
        Result {
            foreground_offset_physical: self.foreground_offset_viewport * self.device_scale_factor,
            background_offset_physical: self
                .foreground_to_background_offset(self.foreground_offset_viewport)
                * self.device_scale_factor,
            done: false,
        }
    }

    /// Switch to a different spring model for various reasons.
    pub fn switch_spring_for_reason(&mut self, reason: SwitchSpringReason) {
        match reason {
            SwitchSpringReason::GestureCancelled | SwitchSpringReason::GestureInvoked => {
                // The navigation just started by the caller in the same atomic
                // callstack if the user decides to start the navigation. The
                // navigation hasn't committed or been cancelled yet.
                assert_eq!(self.navigation_state, NavigationState::NotStarted);

                if reason == SwitchSpringReason::GestureCancelled {
                    self.navigation_state = NavigationState::Cancelled;
                }
                if reason == SwitchSpringReason::GestureInvoked {
                    self.navigation_state = NavigationState::Started;
                }
                // The next `on_animate()` call will switch to `SpringCancel` or
                // `SpringCommitPending`.
            }
            SwitchSpringReason::BeforeUnloadDispatched => {
                self.navigation_state = NavigationState::BeforeUnloadDispatched;
                // On the next `on_animate()`, the driver switches to
                // `SpringCommitPending`.
            }
            SwitchSpringReason::BeforeUnloadShown => {
                assert_eq!(
                    self.navigation_state,
                    NavigationState::BeforeUnloadDispatched
                );
                self.navigation_state = NavigationState::BeforeUnloadShown;
                // On the next `on_animate()`, the driver switches to
                // `SpringCancel`.
            }
            SwitchSpringReason::BeforeUnloadAckProceed => {
                assert_eq!(self.navigation_state, NavigationState::BeforeUnloadShown);
                self.navigation_state = NavigationState::BeforeUnloadAckedProceed;
                // On the next `on_animate()`, the driver switches to
                // `SpringCommitPending`.
            }
            SwitchSpringReason::CancelledBeforeStart => {
                self.navigation_state = NavigationState::Cancelled;
            }
        }
    }

    /// Called when the navigation is finished (destruction of the navigation
    /// request). The caller is responsible for reacting to the targeted
    /// navigation request.
    pub fn on_navigation_finished(&mut self, committed: bool) {
        match self.navigation_state {
            // For a gesture navigation that doesn't have a BeforeUnload handler.
            // It's possible the navigation commits so fast that the
            // commit-pending spring hasn't played a single frame.
            // A navigation starts after running the BeforeUnload handler.
            NavigationState::Started
            | NavigationState::BeforeUnloadDispatched
            | NavigationState::BeforeUnloadAckedProceed => {}
            // A navigation needs to start first. Not reachable because the
            // browser is waiting for the ack from the renderer. A cancelled
            // navigation should never commit. A navigation can only commit
            // (finish) once.
            NavigationState::NotStarted
            | NavigationState::BeforeUnloadShown
            | NavigationState::Cancelled
            | NavigationState::Committed => {
                unreachable!("OnNavigationFinished() in an unexpected state")
            }
        }

        self.navigation_state = if committed {
            NavigationState::Committed
        } else {
            NavigationState::Cancelled
        };
    }

    /// Returns true if the current animation is driven by the commit-pending
    /// spring, and the animation has reached the commit-pending position.
    pub fn reached_commit_pending(&self) -> bool {
        self.animation_driver == Driver::SpringCommitPending
            && self.foreground_has_reached_target_commit_pending
    }

    /// Records the starting point of the next animation driver. Called every
    /// time the driver changes.
    fn start_animating(&mut self, time: TimeTicks) {
        self.animation_start_time = time;
        self.animation_start_offset_viewport = self.foreground_offset_viewport;
    }

    /// Calculates the background layer's viewport offset based on the
    /// foreground.
    fn foreground_to_background_offset(&self, fg_offset_viewport: f32) -> f32 {
        let mut bg_offset_viewport: f32 = 0.0;

        if (self.animation_driver == Driver::SpringCommitPending
            || self.animation_driver == Driver::SpringInvoke)
            && self.foreground_has_reached_target_commit_pending
        {
            // Do not bounce the background page when the foreground page has
            // reached the commit-pending point, once we have switched to the
            // commit-pending spring or the invoke spring.
            return bg_offset_viewport;
        }

        // Maps:
        // fg_offset_viewport      0 -> 0.85W -> W
        // To:
        // bg_offset_viewport -0.25W ->     0 -> 0
        let fg_commit_position_viewport = self.viewport_width * Self::TARGET_COMMIT_PENDING_RATIO;
        // If the foreground has passed the commit position, the background
        // should be at origin.
        if fg_offset_viewport > fg_commit_position_viewport {
            return bg_offset_viewport;
        }
        let fg_progress_to_commit_position = fg_offset_viewport / fg_commit_position_viewport;
        bg_offset_viewport = (1.0 - fg_progress_to_commit_position)
            * Self::SCREENSHOT_INITIAL_POSITION_RATIO
            * self.viewport_width;
        bg_offset_viewport
    }

    /// Calculates the foreground layer's viewport offset based on the finger's
    /// movement.
    fn finger_drag_curve(&self, movement_viewport: f32) -> f32 {
        self.foreground_offset_viewport + Self::TARGET_COMMIT_PENDING_RATIO * movement_viewport
    }

    /// Interpolates the velocity based on `touch_points_history`.
    fn calculate_velocity(&self, time: TimeTicks) -> f32 {
        let timestamps: Vec<f32> = self
            .touch_points_history
            .iter()
            .map(|p| in_milliseconds_f(time - p.timestamp) as f32)
            .collect();
        let positions: Vec<f32> = self
            .touch_points_history
            .iter()
            .map(|p| p.position_viewport)
            .collect();
        solve_least_square(&timestamps, &positions)
    }

    /// Records `commit_pending_acceleration_start`, if needed.
    fn record_commit_pending_acceleration_start_if_needed(
        &mut self,
        request_animation_frame: TimeTicks,
    ) {
        if self.animation_driver == Driver::SpringCommitPending
            && self.navigation_state == NavigationState::Committed
        {
            let vel = self.spring_commit_pending.compute_velocity();
            if is_valid_velocity(vel) && vel > FLOAT_TOLERANCE {
                // If the navigation is committed and `spring_commit_pending` is
                // moving at the opposite direction of the invoke animation,
                // record the first requested frame's timestamp. This timestamp
                // is used to speed up the opposite-moving animation of the
                // commit-pending spring.
                if self.commit_pending_acceleration_start.is_null() {
                    self.commit_pending_acceleration_start = request_animation_frame;
                }
            } else {
                // `spring_commit_pending` moves in the same direction as the
                // invoke animation. Reset `commit_pending_acceleration_start`.
                self.commit_pending_acceleration_start = TimeTicks::default();
            }
        }
    }

    /// Advances the physics model to the next animation driver at
    /// `request_animation_frame`. Updates `animation_driver` and sets its
    /// initial velocity. No-op for the terminal drivers.
    fn advance_to_next_animation_driver(&mut self, request_animation_frame: TimeTicks) {
        match self.animation_driver {
            Driver::DragCurve => {
                // We can only reach here once.
                assert!(self.last_request_animation_frame.is_null());
                self.start_animating(request_animation_frame);
                let finger_vel = self.calculate_velocity(request_animation_frame);
                if self.navigation_state == NavigationState::Cancelled
                    || self.navigation_state == NavigationState::BeforeUnloadShown
                {
                    self.animation_driver = Driver::SpringCancel;
                    // The sign of the velocities from the drag curve and the
                    // cancel spring have opposite semantics.
                    self.spring_cancel.set_initial_velocity(-finger_vel);
                } else if self.navigation_state == NavigationState::Committed {
                    self.animation_driver = Driver::SpringInvoke;
                    self.spring_invoke.set_initial_velocity(finger_vel);
                } else {
                    // This can happen when the renderer sends the BeforeUnload
                    // ack back to the browser so fast that the cancel spring
                    // hasn't played a single frame thus we are still at
                    // `Driver::DragCurve`.
                    assert!(
                        self.navigation_state == NavigationState::Started
                            || self.navigation_state == NavigationState::BeforeUnloadDispatched
                            || self.navigation_state == NavigationState::BeforeUnloadAckedProceed
                    );
                    self.animation_driver = Driver::SpringCommitPending;
                    self.spring_commit_pending.set_initial_velocity(finger_vel);
                }
            }
            Driver::SpringCommitPending => {
                // It is rare but possible that we haven't played a single frame
                // with the commit-pending spring, where
                // `last_request_animation_frame` is null.
                let start_animating_raf = if !self.last_request_animation_frame.is_null() {
                    self.last_request_animation_frame
                } else {
                    request_animation_frame
                };
                if self.commit_pending_acceleration_start.is_null()
                    && self.navigation_state == NavigationState::Committed
                {
                    // Only switch from the commit-pending spring to the invoke
                    // spring when the commit-pending spring is moving in the
                    // same direction as the invoke animation, and the
                    // navigation is committed.
                    self.start_animating(start_animating_raf);
                    self.animation_driver = Driver::SpringInvoke;
                    let velocity = self.spring_commit_pending.compute_velocity();
                    self.spring_invoke.set_initial_velocity(velocity);
                } else if self.navigation_state == NavigationState::Cancelled
                    || self.navigation_state == NavigationState::BeforeUnloadShown
                {
                    self.start_animating(start_animating_raf);
                    self.animation_driver = Driver::SpringCancel;
                    self.spring_cancel.set_initial_velocity(1.0);
                } else {
                    // Keep running the commit-pending animation if it is being
                    // accelerated, the navigation hasn't reached its final
                    // state, or the renderer hasn't acked the BeforeUnload
                    // message yet.
                    let commit_pending_being_accelerated =
                        !self.last_request_animation_frame.is_null()
                            && self.navigation_state == NavigationState::Committed;
                    let nav_started = self.navigation_state == NavigationState::Started
                        || self.navigation_state == NavigationState::BeforeUnloadAckedProceed;
                    let nav_requested =
                        self.navigation_state == NavigationState::BeforeUnloadDispatched;
                    assert!(commit_pending_being_accelerated || nav_started || nav_requested);
                }
            }
            Driver::SpringCancel => {
                if self.navigation_state == NavigationState::BeforeUnloadAckedProceed {
                    // We only switch away from `SpringCancel` when the renderer
                    // has acked the BeforeUnload message and the navigation
                    // should proceed.
                    //
                    // It's visually incorrect to use
                    // `last_request_animation_frame` here: the first frame of
                    // the commit-pending spring starts now.
                    self.start_animating(request_animation_frame);
                    self.animation_driver = Driver::SpringCommitPending;
                    // Set the initial velocity to zero because the
                    // commit-pending (or invoke) spring will move the active
                    // page across the entire viewport.
                    self.spring_commit_pending.set_initial_velocity(0.0);
                } else if self.navigation_state == NavigationState::Committed {
                    // Also rare but possible for the navigation to commit so
                    // fast that the commit-pending spring hasn't played a single
                    // frame. Directly switch to the invoke spring.
                    self.start_animating(request_animation_frame);
                    self.animation_driver = Driver::SpringInvoke;
                    self.spring_invoke.set_initial_velocity(0.0);
                }
            }
            // Shouldn't switch from the terminal states.
            Driver::SpringInvoke => return,
        }

        if !is_valid_velocity(self.spring_invoke.initial_velocity()) {
            self.spring_invoke.set_initial_velocity(-2.0);
        }
        if !is_valid_velocity(self.spring_commit_pending.initial_velocity()) {
            self.spring_commit_pending.set_initial_velocity(0.0);
        }
        if !is_valid_velocity(self.spring_cancel.initial_velocity()) {
            self.spring_cancel.set_initial_velocity(-1.0);
        }
    }

    /// Normalizes `request_animation_frame` with respect to the start of the
    /// animation (i.e., when the current animation driver first took over).
    fn calculate_request_animation_frame_since_start(
        &self,
        request_animation_frame: TimeTicks,
    ) -> TimeDelta {
        // Shouldn't be called for the drag curve animation.
        assert_ne!(self.animation_driver, Driver::DragCurve);

        let mut raf_since_start = request_animation_frame - self.animation_start_time;

        // Accelerate the commit-pending animation if necessary.
        if !self.commit_pending_acceleration_start.is_null() {
            assert_eq!(self.navigation_state, NavigationState::Committed);
            assert_eq!(self.animation_driver, Driver::SpringCommitPending);
            // Add a delta to all the left-moving frames. This "speeds up" the
            // spring animation, so it can start to move to the right sooner.
            raf_since_start += request_animation_frame - self.commit_pending_acceleration_start;
        }

        raf_since_start
    }
}

#[cfg(test)]
mod tests;
