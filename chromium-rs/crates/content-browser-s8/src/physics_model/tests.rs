// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;

const SCREEN_WIDTH_FOR_TESTING: f32 = 1080.0;

/// Gives out the timestamps in the order the C++ fixture does. The C++ starts
/// from `base::TimeTicks::Now()`, and a fixed origin is used here instead.
struct Clock(TimeTicks);

impl Clock {
    fn new() -> Self {
        Self(TimeTicks::from_origin(TimeDelta::from_secs(1000)))
    }

    fn after_ms(&mut self, ms: i64) -> TimeTicks {
        self.0 = self.0 + TimeDelta::from_millis(ms);
        self.0
    }
}

#[derive(Clone, Copy, Debug)]
struct Expect {
    fg: f32,
    bg: f32,
    done: bool,
}

fn e(fg: f32, bg: f32, done: bool) -> Expect {
    Expect { fg, bg, done }
}

/// Same as `operator==` of the C++ test: `done` is exact, the offsets are
/// equal within 0.01.
fn check(actual: Result, expected: Expect) {
    assert_eq!(actual.done, expected.done, "actual {actual:?}");
    assert!(
        is_approximately_equal(actual.background_offset_physical, expected.bg, 0.01),
        "actual {actual:?}, expected {expected:?}"
    );
    assert!(
        is_approximately_equal(actual.foreground_offset_physical, expected.fg, 0.01),
        "actual {actual:?}, expected {expected:?}"
    );
}

/// A finger movement, its timestamp, and the expected result.
type Gesture = (f32, TimeTicks, Expect);

/// Builds gestures from rows of (movement, delta in ms, fg, bg).
fn gestures(clock: &mut Clock, rows: &[(f32, i64, f32, f32)]) -> Vec<Gesture> {
    rows.iter()
        .map(|&(movement, ms, fg, bg)| (movement, clock.after_ms(ms), e(fg, bg, false)))
        .collect()
}

/// Builds spring frames from rows of (delta in ms, fg, bg, done).
fn springs(clock: &mut Clock, rows: &[(i64, f32, f32, bool)]) -> Vec<(TimeTicks, Expect)> {
    rows.iter()
        .map(|&(ms, fg, bg, done)| (clock.after_ms(ms), e(fg, bg, done)))
        .collect()
}

fn run_gestures(model: &mut PhysicsModel, gestures: &[Gesture]) {
    for &(movement, timestamp, expected) in gestures {
        check(model.on_gesture_progressed(movement, timestamp), expected);
    }
}

fn run_springs(model: &mut PhysicsModel, frames: &[(TimeTicks, Expect)]) {
    for &(timestamp, expected) in frames {
        check(model.on_animate(timestamp), expected);
    }
}

fn new_model() -> PhysicsModel {
    // Simulates a Pixel6/7. The commit-stop position is 918px.
    PhysicsModel::new(SCREEN_WIDTH_FOR_TESTING as i32, 2.625)
}

/// The nine gestures of the C++ fixture: 0px to 900px in steps of 100px,
/// before the commit-stop position.
fn nine_gestures(clock: &mut Clock, increment_ms: i64) -> Vec<Gesture> {
    let fg = [85.0, 170.0, 255.0, 340.0, 425.0, 510.0, 595.0, 680.0, 765.0];
    let bg = [
        -245.0, -220.0, -195.0, -170.0, -145.0, -120.0, -95.0, -70.0, -45.0,
    ];
    let mut out = Vec::new();
    for (i, (&fg, &bg)) in fg.iter().zip(bg.iter()).enumerate() {
        let ms = if i == 0 { 0 } else { increment_ms };
        out.push((100.0, clock.after_ms(ms), e(fg, bg, false)));
    }
    out
}

/// The ten gestures of the C++ fixture: the nine, plus one that is past the
/// commit-stop position.
fn ten_gestures(clock: &mut Clock, increment_ms: i64) -> Vec<Gesture> {
    let mut out = nine_gestures(clock, increment_ms);
    out.push((100.0, clock.after_ms(increment_ms), e(850.0, -20.0, false)));
    out
}

// Exercises the finger drag curve and the invoke spring, and skips the
// commit-stop spring completely. The finger lifts from the screen BEFORE the
// commit-stop position.
#[test]
fn progress_invoke_lift_before_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = nine_gestures(&mut clock, 100);
    let invoke = springs(
        &mut clock,
        &[
            (100, 765.0, -45.0, false),
            (100, 1035.0, 0.0, false),
            (100, 1078.0, 0.0, false),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    // The UI thread is busy, so `on_animate()` is not called after the lift.
    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    model.on_navigation_finished(true);

    run_springs(&mut model, &invoke);
}

// Exercises the finger drag curve and the invoke spring, and skips the
// commit-stop spring completely. The finger lifts from the screen AFTER the
// commit-stop position.
#[test]
fn progress_invoke_lift_after_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = ten_gestures(&mut clock, 100);
    let invoke = springs(
        &mut clock,
        &[
            (100, 850.0, -20.0, false),
            (100, 1048.0, 0.0, false),
            (100, 1079.0, 0.0, false),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    model.on_navigation_finished(true);

    run_springs(&mut model, &invoke);
}

// Exercises the finger drag curve, the commit-stop and the invoke springs. The
// finger lifts from the screen BEFORE the commit-stop position.
#[test]
fn progress_commit_stop_invoke_lift_before_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = nine_gestures(&mut clock, 50);
    let commit_stop = springs(
        &mut clock,
        &[
            (50, 765.0, -45.0, false),
            (50, 836.0, -24.0, false),
            (50, 881.0, -11.0, false),
            (50, 909.0, -3.0, false),
            (50, 923.0, 0.0, false),
            (50, 930.0, 0.0, false),
            (50, 931.0, 0.0, false),
            // The commit-stop spring is bouncing back (towards the left).
            (50, 930.0, 0.0, false),
            (50, 928.0, 0.0, false),
        ],
    );
    let invoke = springs(
        &mut clock,
        &[
            (100, 1058.0, 0.0, false),
            (100, 1079.0, 0.0, true),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    run_springs(&mut model, &commit_stop);

    model.on_navigation_finished(true);
    run_springs(&mut model, &invoke);
}

#[test]
fn progress_commit_stop_invoke_one_gesture() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = gestures(&mut clock, &[(700.0, 0, 595.0, -95.0)]);
    let commit_stop = springs(
        &mut clock,
        &[
            (100, 595.0, -95.0, false),
            (100, 673.0, -72.0, false),
            (100, 788.0, -38.0, false),
        ],
    );
    let invoke = springs(
        &mut clock,
        &[
            (100, 1039.0, 0.0, false),
            (100, 1078.0, 0.0, false),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    run_springs(&mut model, &commit_stop);

    model.on_navigation_finished(true);
    run_springs(&mut model, &invoke);
}

#[test]
fn progress_commit_stop_invoke_lift_after_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = ten_gestures(&mut clock, 50);
    let commit_stop = springs(
        &mut clock,
        &[
            (50, 850.0, -20.0, false),
            (50, 914.0, -1.0, false),
            (50, 946.0, 0.0, false),
            (50, 957.0, 0.0, false),
            (50, 958.0, 0.0, false),
            (50, 952.0, 0.0, false),
            (50, 945.0, 0.0, false),
            (50, 938.0, 0.0, false),
        ],
    );
    let invoke = springs(
        &mut clock,
        &[
            (100, 1059.0, 0.0, false),
            (100, 1079.0, 0.0, true),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
            (100, SCREEN_WIDTH_FOR_TESTING, 0.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    run_springs(&mut model, &commit_stop);

    model.on_navigation_finished(true);
    run_springs(&mut model, &invoke);
}

#[test]
fn progress_cancel_lift_before_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = nine_gestures(&mut clock, 10);
    let cancel = springs(
        &mut clock,
        &[
            (10, 765.0, -45.0, false),
            (10, 798.0, -35.0, false),
            (10, 756.0, -48.0, false),
            (100, 72.0, -249.0, false),
            (100, 0.0, -270.0, true),
            (100, 0.0, -270.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureCancelled);
    run_springs(&mut model, &cancel);
}

#[test]
fn progress_cancel_lift_after_commit_stop() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = ten_gestures(&mut clock, 100);
    let cancel = springs(
        &mut clock,
        &[
            (100, 850.0, -20.0, false),
            (100, 115.0, -236.0, false),
            (100, 0.0, -270.0, true),
            (100, 0.0, -270.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureCancelled);
    run_springs(&mut model, &cancel);
}

#[test]
fn progress_and_cancel_nav() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = gestures(
        &mut clock,
        &[
            (100.0, 0, 85.0, -245.0),
            (100.0, 20, 170.0, -220.0),
            (100.0, 20, 255.0, -195.0),
            (-100.0, 20, 170.0, -220.0),
            (-100.0, 20, 85.0, -245.0),
            (-80.0, 20, 17.0, -265.0),
        ],
    );
    let cancel = springs(
        &mut clock,
        &[
            (10, 17.0, -265.0, false),
            (10, 9.0, -267.0, false),
            (10, 4.0, -269.0, false),
            (10, 1.0, -270.0, true),
            (10, 0.0, -270.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    model.on_navigation_finished(false);
    run_springs(&mut model, &cancel);
}

#[test]
fn progress_commit_pending_and_cancel_nav() {
    let mut model = new_model();
    let mut clock = Clock::new();
    let g = nine_gestures(&mut clock, 25);
    let commit_stop = springs(
        &mut clock,
        &[
            (100, 765.0, -45.0, false),
            (100, 960.0, 0.0, false),
            (100, 990.0, 0.0, false),
            (100, 969.0, 0.0, false),
        ],
    );
    let cancel = springs(
        &mut clock,
        &[
            (50, 520.0, -117.0, false),
            (50, 139.0, -229.0, false),
            (50, 21.0, -264.0, false),
            (100, 0.0, -270.0, true),
        ],
    );

    run_gestures(&mut model, &g);

    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);
    run_springs(&mut model, &commit_stop);

    model.on_navigation_finished(false);
    run_springs(&mut model, &cancel);
}

#[test]
fn commit_pending_spring_overshoot_left_edge() {
    let mut model = new_model();
    let mut clock = Clock::new();

    model.on_gesture_progressed(1000.0, clock.after_ms(0));
    for _ in 0..10 {
        model.on_gesture_progressed(-100.0, clock.after_ms(1));
    }
    model.switch_spring_for_reason(SwitchSpringReason::GestureInvoked);

    for _ in 0..3 {
        let frame = model.on_animate(clock.after_ms(100));
        assert!(frame.foreground_offset_physical >= 0.0, "{frame:?}");
        assert!(
            frame.foreground_offset_physical <= SCREEN_WIDTH_FOR_TESTING,
            "{frame:?}"
        );
    }
}
