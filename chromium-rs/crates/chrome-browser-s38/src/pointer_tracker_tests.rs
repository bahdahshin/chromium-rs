// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/pointer_tracker_unittest.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::PointF;

use crate::pointer_tracker::{Config, PointerTracker};

/// `kStart`: one minute after the origin.
fn start_time() -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs(60)
}

fn at(offset: TimeDelta) -> TimeTicks {
    start_time() + offset
}

fn s(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

/// `kRadius`: the dwell radius. A dwell's centroid is within this of the resting spot.
const K_RADIUS: f32 = 12.0;

fn pt(x: f32, y: f32) -> PointF {
    PointF::new(x, y)
}

fn assert_point_near(actual: PointF, expected: PointF, tolerance: f32) {
    assert!(
        (actual.x() - expected.x()).abs() <= tolerance
            && (actual.y() - expected.y()).abs() <= tolerance,
        "point {actual:?} is not within {tolerance} of {expected:?}"
    );
}

/// Records a straight move from `from` to `to` with a sample every `step`,
/// starting at `start` and ending exactly at `start + duration` on `to`.
fn move_pointer(
    tracker: &mut PointerTracker,
    start: TimeDelta,
    duration: TimeDelta,
    from: PointF,
    to: PointF,
    step: TimeDelta,
) {
    let mut t = TimeDelta::ZERO;
    loop {
        t = t.min(duration);
        let fraction = if duration == TimeDelta::ZERO {
            1.0f32
        } else {
            (t.in_micros() as f64 / duration.in_micros() as f64) as f32
        };
        let point = pt(
            from.x() + (to.x() - from.x()) * fraction,
            from.y() + (to.y() - from.y()) * fraction,
        );
        tracker.record_sample(at(start + t), point, false);
        if t >= duration {
            break;
        }
        t += step;
    }
}

#[test]
fn empty_tracker_has_no_samples() {
    let mut tracker = PointerTracker::new();
    assert!(tracker.resolve_locations(at(s(4)), at(s(5))).is_empty());
}

// A pointer that stopped recently is dwelling where it stopped.
#[test]
fn recent_sample_is_returned() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), false);
    tracker.record_sample(at(s(1)), pt(300.0, 200.0), false);

    let results = tracker.resolve_locations(at(s(0)), at(s(3)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(300.0, 200.0));
    assert_eq!(results[0].time, at(s(1)));
    assert!(!results[0].is_press);
    assert!(results[0].is_dwell);
}

#[test]
fn press_is_reported() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), true);

    let results = tracker.resolve_locations(at(s(0)), at(s(1)));
    assert_eq!(results.len(), 1);
    assert!(results[0].is_press);
}

// Aura synthesizes mouse moves at the pointer's current position when content
// changes under it. Those are not movement, so they must not keep a parked
// pointer looking active.
#[test]
fn move_to_same_point_is_not_movement() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), false);
    for i in 1..=20 {
        tracker.record_sample(at(s(i)), pt(10.0, 10.0), false);
    }
    assert_eq!(tracker.sample_count_for_testing(), 1);

    // 20 s after the real move the pointer is parked despite the synthesized
    // moves at 1 s..20 s.
    assert!(tracker.resolve_locations(at(s(19)), at(s(20))).is_empty());

    // A press at the same point is a gesture and counts.
    tracker.record_sample(at(s(21)), pt(10.0, 10.0), true);
    assert_eq!(tracker.resolve_locations(at(s(21)), at(s(21))).len(), 1);
}

// A pointer that had not moved for longer than the idle limit when the turn's
// window opened is parked, not pointing: nothing is returned so no image is
// captured. How long the turn has lasted makes no difference.
#[test]
fn parked_pointer_has_no_samples() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), false);

    // The turn starts at 17 s, so its window opens 16 s after the pointer
    // arrived; the idle limit is 15 s.
    assert!(tracker.resolve_locations(at(s(17)), at(s(18))).is_empty());
    // History is 20 s, so the sample is still kept.
    assert_eq!(tracker.sample_count_for_testing(), 1);

    // A window opening right at the limit still counts, whether the tool is
    // called right away or 3 s into the turn.
    assert_eq!(tracker.resolve_locations(at(s(16)), at(s(16))).len(), 1);
    assert_eq!(tracker.resolve_locations(at(s(16)), at(s(19))).len(), 1);
}

// Samples older than the history as of now are only still there because
// nothing has been recorded since; resolving prunes them.
#[test]
fn samples_older_than_history_are_pruned() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), false);

    // The window opens at 9 s, within the idle limit, but the tool is called
    // 21 s after the sample.
    assert!(tracker.resolve_locations(at(s(10)), at(s(21))).is_empty());
    assert_eq!(tracker.sample_count_for_testing(), 0);
}

#[test]
fn old_samples_are_pruned() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(1.0, 1.0), false);
    tracker.record_sample(at(s(10)), pt(2.0, 2.0), false);
    assert_eq!(tracker.sample_count_for_testing(), 2);

    // History is 20 s. A sample exactly 20 s old is still kept.
    tracker.record_sample(at(s(20)), pt(3.0, 3.0), false);
    assert_eq!(tracker.sample_count_for_testing(), 3);

    // The first two fall out; the sample at 20 s and the new one stay.
    tracker.record_sample(at(s(31)), pt(4.0, 4.0), false);
    assert_eq!(tracker.sample_count_for_testing(), 2);
}

#[test]
fn sample_count_is_capped() {
    let config = Config {
        max_samples: 10,
        ..Config::default()
    };
    let mut tracker = PointerTracker::with_config(config);
    for i in 0..50 {
        tracker.record_sample(at(ms(16 * i)), pt(i as f32, 0.0), false);
    }
    assert_eq!(tracker.sample_count_for_testing(), 10);

    // The most recent samples are the ones kept.
    let results = tracker.resolve_locations(at(s(0)), at(ms(800)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(49.0, 0.0));
}

// Moves that arrive faster than the sampling interval are dropped; presses
// never are.
#[test]
fn moves_within_min_interval_are_dropped() {
    let mut tracker = PointerTracker::new();
    for t in [0, 5, 10, 16, 20, 32] {
        tracker.record_sample(at(ms(t)), pt(t as f32, 0.0), false);
    }
    assert_eq!(tracker.sample_count_for_testing(), 3);

    tracker.record_sample(at(ms(33)), pt(33.0, 0.0), true);
    assert_eq!(tracker.sample_count_for_testing(), 4);
}

#[test]
fn out_of_order_sample_takes_the_last_samples_time() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(2)), pt(1.0, 1.0), false);
    // A press, so that it is kept despite being within the sampling interval of
    // the (clamped) previous time.
    tracker.record_sample(at(s(1)), pt(500.0, 500.0), true);

    let results = tracker.resolve_locations(at(s(0)), at(s(3)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(500.0, 500.0));
    assert_eq!(results[0].time, at(s(2)));
}

#[test]
fn clear_forgets_everything() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(1.0, 1.0), false);
    tracker.clear();
    assert_eq!(tracker.sample_count_for_testing(), 0);
    assert!(tracker.resolve_locations(at(s(0)), at(s(1))).is_empty());
}

// The common case: the user moves to a spot, stops, and speaks. No samples
// arrive while the pointer is still, so the dwell is inferred from the gap.
#[test]
fn hover_then_speak_is_a_dwell() {
    let mut tracker = PointerTracker::new();
    move_pointer(
        &mut tracker,
        s(0),
        ms(500),
        pt(0.0, 0.0),
        pt(300.0, 200.0),
        ms(16),
    );

    // Pointer rests at (300, 200). The user starts speaking 1 s later and the
    // tool is called 2 s after that.
    let results = tracker.resolve_locations(at(ms(1500)), at(ms(3500)));
    assert_eq!(results.len(), 1);
    assert_point_near(results[0].point, pt(300.0, 200.0), K_RADIUS);
    // The run began with the last few samples of the approach.
    assert!(results[0].time <= at(ms(500)));
    assert!(results[0].time >= at(ms(400)));
    assert!(results[0].is_dwell);
    assert!(!results[0].is_press);
}

// A pointer that stopped well before the turn is still returned if it
// arrived within the idle limit, even though no sample falls in the window.
#[test]
fn position_before_window_counts_if_recent() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(0)), pt(10.0, 10.0), false);

    // Turn starts 5 s later; window opens at 4 s, after the only sample.
    let results = tracker.resolve_locations(at(s(5)), at(s(6)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(10.0, 10.0));
    assert!(results[0].is_dwell);
}

// Movement during the turn with no pause anywhere falls back to the most
// recent position.
#[test]
fn continuous_motion_falls_back_to_latest_sample() {
    let mut tracker = PointerTracker::new();
    // Turn starts at 1 s; the pointer sweeps across the page from 1 s to 3 s and
    // the tool is called at exactly 3 s, so no run lasts 300 ms.
    move_pointer(
        &mut tracker,
        s(1),
        s(2),
        pt(0.0, 0.0),
        pt(1000.0, 0.0),
        ms(16),
    );

    let results = tracker.resolve_locations(at(s(1)), at(s(3)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(1000.0, 0.0));
    assert!(!results[0].is_dwell);
}

// The most recent dwell comes first; with max_results raised, earlier
// dwells follow it, up to the cap.
#[test]
fn multiple_results_are_newest_first_and_capped() {
    let config = Config {
        max_results: 2,
        ..Config::default()
    };
    let mut tracker = PointerTracker::with_config(config);
    tracker.record_sample(at(s(0)), pt(100.0, 100.0), false);
    move_pointer(
        &mut tracker,
        s(1),
        ms(500),
        pt(100.0, 100.0),
        pt(500.0, 100.0),
        ms(16),
    );
    // Dwell at B from 1.5 s to 3 s, then move to C and dwell there.
    move_pointer(
        &mut tracker,
        s(3),
        ms(500),
        pt(500.0, 100.0),
        pt(500.0, 400.0),
        ms(16),
    );

    let results = tracker.resolve_locations(at(s(0)), at(s(5)));
    assert_eq!(results.len(), 2);
    assert_point_near(results[0].point, pt(500.0, 400.0), K_RADIUS);
    assert_point_near(results[1].point, pt(500.0, 100.0), K_RADIUS);
    assert!(results[0].is_dwell);
    assert!(results[1].is_dwell);
}

// A click is the strongest pointing gesture: it counts even if the pointer
// immediately moves on, and a click where the pointer already rests does not
// make a second result for the same spot. A press's own point is returned
// rather than its run's centroid.
#[test]
fn press_counts_without_dwelling() {
    let config = Config {
        max_results: 3,
        ..Config::default()
    };
    let mut tracker = PointerTracker::with_config(config);
    tracker.record_sample(at(s(0)), pt(100.0, 100.0), false);
    tracker.record_sample(at(s(1)), pt(101.0, 100.0), true);
    // Move away, click without stopping, keep moving until the tool is called.
    move_pointer(
        &mut tracker,
        ms(1500),
        ms(500),
        pt(101.0, 100.0),
        pt(500.0, 300.0),
        ms(16),
    );
    tracker.record_sample(at(ms(2016)), pt(520.0, 310.0), true);
    move_pointer(
        &mut tracker,
        ms(2032),
        ms(468),
        pt(540.0, 320.0),
        pt(900.0, 600.0),
        ms(16),
    );

    let results = tracker.resolve_locations(at(ms(0)), at(ms(2500)));
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].point, pt(520.0, 310.0));
    assert!(results[0].is_press);
    assert!(results[0].is_dwell);
    assert_eq!(results[1].point, pt(101.0, 100.0));
    assert!(results[1].is_press);
    assert_eq!(results[1].time, at(s(0)));
}

// Only the part of a run inside the turn's window counts. A pointer that rested
// (and was clicked) at a spot before the window but moves away right after the
// window opens did not dwell there during the turn.
#[test]
fn rest_before_window_only_counts_inside_window() {
    let config = Config {
        max_results: 3,
        ..Config::default()
    };
    let mut tracker = PointerTracker::with_config(config);
    // Clicked at A well before the turn, e.g. during the previous turn.
    tracker.record_sample(at(s(0)), pt(100.0, 100.0), true);
    // The turn starts at 5 s, so the window opens at 4 s. The pointer leaves A
    // 100 ms later and keeps moving until the tool is called.
    move_pointer(
        &mut tracker,
        ms(4100),
        ms(900),
        pt(100.0, 100.0),
        pt(900.0, 100.0),
        ms(16),
    );

    let results = tracker.resolve_locations(at(s(5)), at(s(5)));
    // A is neither a dwell nor a press for this turn, so the fallback applies.
    assert_eq!(results.len(), 1);
    assert_point_near(results[0].point, pt(900.0, 100.0), K_RADIUS);
    assert!(!results[0].is_dwell);
    assert!(!results[0].is_press);
}

#[test]
fn location_override() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(5)), pt(100.0, 100.0), true);
    tracker.set_location_override(Some(pt(300.0, 200.0)));
    // Neither what is recorded nor being cleared changes the answer.
    tracker.record_sample(at(s(6)), pt(500.0, 100.0), true);
    tracker.clear();

    let results = tracker.resolve_locations(at(s(60)), at(s(61)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].point, pt(300.0, 200.0));
    assert!(results[0].is_press);
    assert!(results[0].is_dwell);

    tracker.set_location_override(None);
    assert_eq!(tracker.resolve_locations(at(s(60)), at(s(61))).len(), 0);
}

#[test]
fn resolve_at_empty_parked_future_and_override() {
    let mut tracker = PointerTracker::new();
    assert_eq!(tracker.resolve_at(at(s(1)), at(s(1))), None);

    // Samples strictly after word_time + word_window_after do not count.
    tracker.record_sample(at(s(5)), pt(100.0, 200.0), false);
    assert_eq!(tracker.resolve_at(at(s(4)), at(s(5))), None);

    // Within the 15 s idle limit (and right at it), the pointer is resting there.
    tracker.clear();
    tracker.record_sample(at(s(0)), pt(50.0, 75.0), false);
    let at_limit = tracker.resolve_at(at(s(15)), at(s(15)));
    let at_limit = at_limit.expect("resting pointer resolves at the idle limit");
    assert_eq!(at_limit.point, pt(50.0, 75.0));
    assert!(!at_limit.is_press);
    assert!(!at_limit.is_area);

    // Past the idle limit, it is parked.
    assert_eq!(
        tracker.resolve_at(at(s(15) + ms(1)), at(s(15) + ms(1))),
        None
    );

    // A later move does not retroactively un-park an earlier time.
    tracker.record_sample(at(s(17)), pt(400.0, 400.0), false);
    assert_eq!(tracker.resolve_at(at(s(16)), at(s(17))), None);
    let resumed = tracker.resolve_at(at(s(17)), at(s(17)));
    let resumed = resumed.expect("moved pointer resolves again");
    assert_eq!(resumed.point, pt(400.0, 400.0));

    // Respects set_location_override().
    tracker.set_location_override(Some(pt(300.0, 200.0)));
    let overridden = tracker.resolve_at(at(s(60)), at(s(60)));
    let overridden = overridden.expect("override resolves");
    assert_eq!(overridden.point, pt(300.0, 200.0));
    assert!(overridden.is_press);
    assert!(!overridden.is_area);
    tracker.set_location_override(None);
    assert_eq!(tracker.resolve_at(at(s(60)), at(s(60))), None);

    // Sample within `idle_limit` of `word_time` (5 s) but older than
    // `now - Config::history` (45 s - 20 s = 25 s) is ignored without pruning
    // `samples_`.
    let mut history_tracker = PointerTracker::new();
    history_tracker.record_sample(at(s(10)), pt(50.0, 60.0), false);
    assert_eq!(history_tracker.sample_count_for_testing(), 1);
    assert_eq!(history_tracker.resolve_at(at(s(15)), at(s(45))), None);
    assert_eq!(history_tracker.sample_count_for_testing(), 1);
}

#[test]
fn resolve_at_exact_interpolated_and_duplicate_time() {
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(100.0, 200.0), false);
        tracker.record_sample(at(ms(1100)), pt(300.0, 600.0), false);
        let now = at(ms(1100));

        let at_start = tracker.resolve_at(at(ms(1000)), now).expect("start");
        assert_eq!(at_start.point, pt(100.0, 200.0));
        assert!(!at_start.is_area);

        let at_quarter = tracker.resolve_at(at(ms(1025)), now).expect("quarter");
        assert_eq!(at_quarter.point, pt(150.0, 300.0));

        let at_mid = tracker.resolve_at(at(ms(1050)), now).expect("mid");
        assert_eq!(at_mid.point, pt(200.0, 400.0));

        let at_end = tracker.resolve_at(at(ms(1100)), now).expect("end");
        assert_eq!(at_end.point, pt(300.0, 600.0));
    }
    // Sparse samples straddling word_time where both are outside the window
    // still interpolate across < min_dwell_duration gaps.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(100.0, 200.0), false);
        tracker.record_sample(at(ms(1200)), pt(300.0, 400.0), false);
        let interpolated = tracker
            .resolve_at(at(ms(1040)), at(ms(1200)))
            .expect("interpolated");
        assert_point_near(interpolated.point, pt(140.0, 240.0), 1.0);
        assert!(!interpolated.is_press);
        assert!(!interpolated.is_area);
    }
    // Duplicate-time press wins; non-press samples resolve to the latest sample.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(s(1)), pt(100.0, 100.0), false);
        tracker.record_sample(at(s(1)), pt(120.0, 140.0), true);
        let resolved = tracker.resolve_at(at(s(1)), at(s(1))).expect("press");
        assert_eq!(resolved.point, pt(120.0, 140.0));
        assert!(resolved.is_press);
    }
    {
        let config = Config {
            min_sample_interval: TimeDelta::ZERO,
            ..Config::default()
        };
        let mut tracker = PointerTracker::with_config(config);
        tracker.record_sample(at(ms(1000)), pt(100.0, 100.0), false);
        tracker.record_sample(at(ms(1000)), pt(180.0, 220.0), false);
        tracker.record_sample(at(ms(1100)), pt(260.0, 300.0), false);
        let resolved = tracker
            .resolve_at(at(ms(1000)), at(ms(1100)))
            .expect("duplicate time");
        assert_eq!(resolved.point, pt(180.0, 220.0));
    }
}

#[test]
fn resolve_at_does_not_interpolate_across_rest_gap() {
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(s(0)), pt(50.0, 75.0), false);
        tracker.record_sample(at(s(17)), pt(400.0, 400.0), false);
        let resting = tracker.resolve_at(at(s(14)), at(s(17))).expect("resting");
        assert_eq!(resting.point, pt(50.0, 75.0));

        let moved = tracker.resolve_at(at(s(17)), at(s(17))).expect("moved");
        assert_eq!(moved.point, pt(400.0, 400.0));
    }
    // Same when both samples around a >= min_dwell_duration rest gap fall inside
    // the word window, including an adjacent-control jump separated by 40 DIPs.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(100.0, 200.0), false);
        tracker.record_sample(at(ms(1400)), pt(140.0, 200.0), false);
        let resting = tracker
            .resolve_at(at(ms(1250)), at(ms(1500)))
            .expect("resting in window");
        assert_eq!(resting.point, pt(100.0, 200.0));
    }
    // Resting at (100, 100) before the window, then moving away inside
    // +word_window_after must still hold the resting target at word_time.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(400)), pt(100.0, 100.0), false);
        tracker.record_sample(at(ms(1050)), pt(300.0, 100.0), false);
        tracker.record_sample(at(ms(1080)), pt(320.0, 100.0), false);
        tracker.record_sample(at(ms(1110)), pt(340.0, 100.0), false);
        let resolved = tracker
            .resolve_at(at(ms(1000)), at(ms(1150)))
            .expect("resting before moving away");
        assert_eq!(resolved.point, pt(100.0, 100.0));
        assert!(!resolved.is_area);
    }
}

#[test]
fn resolve_at_prefers_press_inside_window() {
    let mut tracker = PointerTracker::new();
    tracker.record_sample(at(s(1)), pt(10.0, 10.0), true);
    move_pointer(
        &mut tracker,
        s(2),
        ms(200),
        pt(10.0, 10.0),
        pt(400.0, 400.0),
        ms(16),
    );
    tracker.record_sample(at(ms(2500)), pt(350.0, 360.0), true);
    move_pointer(
        &mut tracker,
        ms(2520),
        ms(100),
        pt(350.0, 360.0),
        pt(500.0, 500.0),
        ms(16),
    );

    let pressed = tracker
        .resolve_at(at(ms(2600)), at(ms(2700)))
        .expect("press in window");
    assert_eq!(pressed.point, pt(350.0, 360.0));
    assert!(pressed.is_press);
    assert!(!pressed.is_area);
}

#[test]
fn resolve_at_interpolates_continuous_sweep_between_words() {
    let mut tracker = PointerTracker::new();
    // Continuous 1 s sweep from (100, 200) to (900, 200).
    move_pointer(
        &mut tracker,
        s(1),
        s(1),
        pt(100.0, 200.0),
        pt(900.0, 200.0),
        ms(16),
    );

    // "from here" at 1.25 s -> (300, 200); "to here" at 1.75 s -> (700, 200).
    let first = tracker.resolve_at(at(ms(1250)), at(ms(2000)));
    let second = tracker.resolve_at(at(ms(1750)), at(ms(2000)));
    let first = first.expect("first word");
    let second = second.expect("second word");
    assert!(!first.is_area);
    assert!(!second.is_area);
    assert_point_near(first.point, pt(300.0, 200.0), 5.0);
    assert_point_near(second.point, pt(700.0, 200.0), 5.0);
}

#[test]
fn resolve_at_detects_area_gesture_and_ignores_small_jitter() {
    let mut tracker = PointerTracker::new();
    // Small 8 DIP hover jitter around (300, 300) should NOT trigger is_area.
    for i in 0..16 {
        let angle = i as f32 * 0.8;
        tracker.record_sample(
            at(ms(1000 + i * 20)),
            pt(300.0 + 8.0 * angle.cos(), 300.0 + 8.0 * angle.sin()),
            false,
        );
    }
    let jitter = tracker
        .resolve_at(at(ms(1300)), at(ms(1350)))
        .expect("jitter");
    assert!(!jitter.is_area);
    assert_point_near(jitter.point, pt(300.0, 300.0), 5.0);

    // Circling over a 120x100 DIP chart centered at (400, 250) triggers is_area.
    tracker.clear();
    const STEPS: i64 = 20;
    for i in 0..=STEPS {
        let angle = (2.0f32 * std::f32::consts::PI * i as f32) / STEPS as f32;
        tracker.record_sample(
            at(ms(2000 + i * 20)),
            pt(400.0 + 60.0 * angle.cos(), 250.0 + 50.0 * angle.sin()),
            false,
        );
    }
    let area = tracker
        .resolve_at(at(ms(2350)), at(ms(2450)))
        .expect("area");
    assert!(area.is_area);
    assert_point_near(area.point, pt(400.0, 250.0), 10.0);
    assert!((area.area_bounds.x() - 340.0).abs() <= 5.0);
    assert!((area.area_bounds.y() - 200.0).abs() <= 5.0);
    assert!((area.area_bounds.width() - 120.0).abs() <= 5.0);
    assert!((area.area_bounds.height() - 100.0).abs() <= 5.0);
}

#[test]
fn resolve_at_trims_incoming_ballistic_transit_before_area() {
    let mut tracker = PointerTracker::new();
    // Fast 600 DIP straight ballistic approach in 160 ms (~3750 DIP/s) from
    // (0, 300) to (600, 300).
    move_pointer(
        &mut tracker,
        ms(1000),
        ms(160),
        pt(0.0, 300.0),
        pt(600.0, 300.0),
        ms(16),
    );
    // Immediately circle around (600, 300) with a 50x40 radius.
    const STEPS: i64 = 16;
    for i in 1..=STEPS {
        let angle = (2.0f32 * std::f32::consts::PI * i as f32) / STEPS as f32;
        tracker.record_sample(
            at(ms(1160 + i * 20)),
            pt(600.0 + 50.0 * angle.cos(), 300.0 + 40.0 * angle.sin()),
            false,
        );
    }
    let resolved = tracker
        .resolve_at(at(ms(1450)), at(ms(1500)))
        .expect("resolved");
    assert!(resolved.is_area);
    assert!(resolved.point.x() > 575.0);
    assert!(resolved.point.x() < 625.0);
    assert!((resolved.point.y() - 300.0).abs() <= 15.0);
    assert!(resolved.area_bounds.x() >= 540.0);
}

#[test]
fn resolve_at_trims_incoming_transit_edges_and_preserves_first_scrub_pass() {
    // Leading micro-jitter before a fast ballistic flick still trims the
    // incoming transit prefix.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(0.0, 300.0), false);
        tracker.record_sample(at(ms(1020)), pt(1.0, 301.0), false);
        tracker.record_sample(at(ms(1040)), pt(0.0, 300.0), false);
        move_pointer(
            &mut tracker,
            ms(1056),
            ms(160),
            pt(0.0, 300.0),
            pt(600.0, 300.0),
            ms(16),
        );
        const STEPS: i64 = 14;
        for i in 1..=STEPS {
            let angle = (2.0f32 * std::f32::consts::PI * i as f32) / STEPS as f32;
            tracker.record_sample(
                at(ms(1216 + i * 16)),
                pt(600.0 + 50.0 * angle.cos(), 300.0 + 40.0 * angle.sin()),
                false,
            );
        }
        let resolved = tracker
            .resolve_at(at(ms(1400)), at(ms(1450)))
            .expect("jitter then flick");
        assert!(resolved.is_area);
        assert!(resolved.point.x() > 575.0);
        assert!(resolved.point.x() < 625.0);
        assert!(resolved.area_bounds.x() >= 540.0);
    }
    // An initial >= min_dwell_duration pause before a fast flick still trims the
    // transit prefix. Without skipping the leading pause, the combined speed
    // drops below 800 DIP/s (300 DIP / 0.46 s = 652 DIP/s) and trimming fails.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(980)), pt(300.0, 300.0), false);
        move_pointer(
            &mut tracker,
            ms(1280),
            ms(160),
            pt(300.0, 300.0),
            pt(600.0, 300.0),
            ms(16),
        );
        const STEPS: i64 = 10;
        for i in 1..=STEPS {
            let angle = (2.0f32 * std::f32::consts::PI * i as f32) / STEPS as f32;
            tracker.record_sample(
                at(ms(1440 + i * 16)),
                pt(600.0 + 50.0 * angle.cos(), 300.0 + 40.0 * angle.sin()),
                false,
            );
        }
        let resolved = tracker
            .resolve_at(at(ms(1480)), at(ms(1620)))
            .expect("pause then flick");
        assert!(resolved.is_area);
        assert!(resolved.point.x() > 575.0);
        assert!(resolved.point.x() < 625.0);
        assert!(resolved.area_bounds.x() >= 540.0);
    }
    // A parallel-axis horizontal scrub after an incoming horizontal flick does
    // not trim away the first forward pass across the scrubbed region (even when
    // the return pass stops short of the left edge at x=580 instead of x=550).
    {
        let mut tracker = PointerTracker::new();
        move_pointer(
            &mut tracker,
            ms(1000),
            ms(80),
            pt(0.0, 300.0),
            pt(400.0, 300.0),
            ms(20),
        );
        tracker.record_sample(at(ms(1100)), pt(550.0, 300.0), false);
        tracker.record_sample(at(ms(1120)), pt(650.0, 300.0), false);
        tracker.record_sample(at(ms(1140)), pt(750.0, 300.0), false);
        tracker.record_sample(at(ms(1160)), pt(650.0, 300.0), false);
        tracker.record_sample(at(ms(1180)), pt(580.0, 300.0), false);
        tracker.record_sample(at(ms(1200)), pt(650.0, 300.0), false);
        tracker.record_sample(at(ms(1220)), pt(750.0, 300.0), false);
        let resolved = tracker
            .resolve_at(at(ms(1200)), at(ms(1250)))
            .expect("scrub");
        assert!(resolved.is_area);
        assert!((resolved.point.x() - 654.0).abs() <= 5.0);
        assert!((resolved.area_bounds.x() - 550.0).abs() <= 5.0);
        assert!((resolved.area_bounds.width() - 200.0).abs() <= 5.0);
    }
}

#[test]
fn resolve_at_does_not_treat_flick_with_overshoot_and_rest_as_area() {
    // Fast flick from (0, 300) toward (500, 300) that overshoots to (535, 300),
    // corrects back to (500, 300), and settles there. Trimming must not isolate
    // the overshoot-correction suffix as an area gesture.
    let mut tracker = PointerTracker::new();
    move_pointer(
        &mut tracker,
        ms(1000),
        ms(80),
        pt(0.0, 300.0),
        pt(470.0, 300.0),
        ms(20),
    );
    tracker.record_sample(at(ms(1100)), pt(535.0, 300.0), false);
    tracker.record_sample(at(ms(1120)), pt(500.0, 300.0), false);
    tracker.record_sample(at(ms(1140)), pt(501.0, 300.0), false);
    tracker.record_sample(at(ms(1160)), pt(500.0, 300.0), false);
    let resolved = tracker
        .resolve_at(at(ms(1160)), at(ms(1300)))
        .expect("flick");
    assert!(!resolved.is_area);
    assert_eq!(resolved.point, pt(500.0, 300.0));
}

#[test]
fn resolve_at_area_gesture_and_press_boundaries() {
    // Gesture with radius > area_gesture_max_radius_dip (300 DIP) is not area.
    {
        let mut tracker = PointerTracker::new();
        const STEPS: i64 = 12;
        for i in 0..=STEPS {
            let angle = (2.0f32 * std::f32::consts::PI * i as f32) / STEPS as f32;
            tracker.record_sample(
                at(ms(1000 + i * 20)),
                pt(400.0 + 320.0 * angle.cos(), 400.0 + 320.0 * angle.sin()),
                false,
            );
        }
        let resolved = tracker
            .resolve_at(at(ms(1120)), at(ms(1260)))
            .expect("large circle");
        assert!(!resolved.is_area);
    }
    // Tortuosity just below 1.8 (~1.68) is not an area gesture, whereas just
    // above 1.8 (~1.89) is an area gesture.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(100.0, 100.0), false);
        tracker.record_sample(at(ms(1060)), pt(115.0, 132.0), false);
        tracker.record_sample(at(ms(1120)), pt(145.0, 132.0), false);
        tracker.record_sample(at(ms(1180)), pt(160.0, 100.0), false);
        let resolved = tracker
            .resolve_at(at(ms(1100)), at(ms(1200)))
            .expect("below threshold");
        assert!(!resolved.is_area);
    }
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(100.0, 100.0), false);
        tracker.record_sample(at(ms(1060)), pt(115.0, 139.0), false);
        tracker.record_sample(at(ms(1120)), pt(145.0, 139.0), false);
        tracker.record_sample(at(ms(1180)), pt(160.0, 100.0), false);
        let resolved = tracker
            .resolve_at(at(ms(1100)), at(ms(1200)))
            .expect("above threshold");
        assert!(resolved.is_area);
    }
    // Two presses within the spoken-word window resolve to the latest press.
    {
        let mut tracker = PointerTracker::new();
        tracker.record_sample(at(ms(1000)), pt(120.0, 140.0), true);
        tracker.record_sample(at(ms(1080)), pt(260.0, 290.0), true);
        let resolved = tracker
            .resolve_at(at(ms(1050)), at(ms(1150)))
            .expect("two presses");
        assert!(resolved.is_press);
        assert!(!resolved.is_area);
        assert_eq!(resolved.point, pt(260.0, 290.0));
    }
}
