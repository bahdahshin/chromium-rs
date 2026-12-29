// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Backoff tests of `sync_scheduler_impl_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use components_sync_base_2::data_type::DataType;
use components_sync_s3::engine::polling_constants::INITIAL_BACKOFF_RETRY_TIME;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{
    default_delay, long_delay, partial_failure, quit_with, record, returns, set, with_effect,
    Fixture, Quit, Ready, SyncShareTimes, RECONFIGURATION_ORIGIN,
};

// Have the syncer fail during commit.  Expect that the scheduler enters
// backoff.
#[test]
fn fail_commit_once() {
    let mut f = Fixture::new_backoff();
    f.env.expect_normal(quit_with(&f.env, false));
    assert!(f.run_and_get_backoff());
    f.stop_sync_scheduler();
    f.tear_down();
}

// Have the syncer fail during download updates and succeed on the first
// retry.  Expect that this clears the backoff state.
#[test]
fn fail_download_once_then_succeed() {
    let mut f = Fixture::new_backoff();
    f.env.expect_normal(returns(false));
    f.env.expect_normal(quit_with(&f.env, true));
    assert!(!f.run_and_get_backoff());
    f.stop_sync_scheduler();
    f.tear_down();
}

// Have the syncer fail during commit and succeed on the first retry.  Expect
// that this clears the backoff state.
#[test]
fn fail_commit_once_then_succeed() {
    let mut f = Fixture::new_backoff();
    f.env.expect_normal(returns(false));
    f.env.expect_normal(quit_with(&f.env, true));
    assert!(!f.run_and_get_backoff());
    f.stop_sync_scheduler();
    f.tear_down();
}

// Have the syncer fail to download updates and fail again on the retry.
// Expect this will leave the scheduler in backoff.
#[test]
fn fail_download_twice() {
    let mut f = Fixture::new_backoff();
    f.env.expect_normal(returns(false));
    f.env.repeat_normal(quit_with(&f.env, false));
    assert!(f.run_and_get_backoff());
    f.stop_sync_scheduler();
    f.tear_down();
}

// Have the syncer fail to get the encryption key yet succeed in downloading
// updates. Expect this will leave the scheduler in backoff.
#[test]
fn fail_get_encryption_key() {
    let mut f = Fixture::new_backoff();
    f.env.expect_configure(returns(false));
    f.env.repeat_configure(quit_with(&f.env, false));
    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched.schedule_configuration(
        RECONFIGURATION_ORIGIN,
        set(&[DataType::Themes]),
        ready.task(),
    );
    f.run_loop();

    assert_eq!(0, ready.count());
    assert!(f.sched.is_global_backoff());
    f.stop_sync_scheduler();
    f.tear_down();
}

// Test that no polls or extraneous nudges occur when in backoff.
#[test]
fn backoff_drops_jobs() {
    let mut f = Fixture::new();
    let poll = TimeDelta::from_millis(10);
    f.sched.on_received_poll_interval_update(poll);
    f.delay.use_mock();

    let times = SyncShareTimes::default();
    f.env.expect_normal(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::AtCount(1), false),
    ));
    f.delay.get_delay_returns(TimeDelta::from_days(1));

    f.start_sync_scheduler(Time::default());

    // This nudge should fail and put us into backoff.  Thanks to our mock
    // GetDelay() setup above, this will be a long backoff.
    let ty = DataType::Themes;
    f.sched.schedule_local_nudge(ty);
    f.run_loop();

    // From this point forward, no SyncShare functions should be invoked.
    f.env.verify_and_clear_syncer();

    // Wait a while (10x poll interval) so a few poll jobs will be attempted.
    f.fast_forward_by(poll.mul(10));

    // Try (and fail) to schedule a nudge.
    f.sched.schedule_local_nudge(ty);

    f.env.verify_and_clear_syncer();
    f.delay.get_delay_forbidden();

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION_ORIGIN, set(&[ty]), ready.task());
    f.pump_loop();
    assert_eq!(0, ready.count());
    f.tear_down();
}

// Test that backoff is shaping traffic properly with consecutive errors.
#[test]
fn backoff_elevation() {
    let mut f = Fixture::new();
    f.delay.use_mock();

    let times = SyncShareTimes::default();
    f.env.repeat_normal(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::AtCount(5), false),
    ));

    let first = INITIAL_BACKOFF_RETRY_TIME;
    let second = TimeDelta::from_millis(20);
    let third = TimeDelta::from_millis(30);
    let fourth = TimeDelta::from_millis(40);
    let fifth = TimeDelta::from_millis(50);
    let sixth = TimeDelta::from_days(1);

    // EXPECT_CALL(GetDelay(first)).WillOnce(Return(second)), and so on, in order.
    let expected = [
        (first, second),
        (second, third),
        (third, fourth),
        (fourth, fifth),
        (fifth, sixth),
    ];
    let calls = Rc::new(Cell::new(0usize));
    let counter = calls.clone();
    f.delay.get_delay_expects(move |last_delay| {
        let index = counter.get();
        counter.set(index + 1);
        let Some(&(arg, result)) = expected.get(index) else {
            panic!("unexpected GetDelay call {index}");
        };
        assert_eq!(arg, last_delay, "GetDelay argument {index}");
        result
    });

    f.start_sync_scheduler(Time::default());

    // Run again with a nudge.
    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();

    assert_eq!(5, times.len());
    assert!(times.get(1) - times.get(0) >= second);
    assert!(times.get(2) - times.get(1) >= third);
    assert!(times.get(3) - times.get(2) >= fourth);
    assert!(times.get(4) - times.get(3) >= fifth);
    f.tear_down();
}

// Test that things go back to normal once a retry makes forward progress.
#[test]
fn backoff_relief() {
    let mut f = Fixture::new();
    f.delay.use_mock();

    let backoff = TimeDelta::from_millis(10);
    f.delay.get_delay_returns(backoff);

    // Optimal start for the post-backoff poll party.
    let optimal_start = f.queue.now_ticks();
    f.start_sync_scheduler(Time::default());

    // Kick off the test with a failed nudge.
    let times = SyncShareTimes::default();
    f.env.expect_normal(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::Always, false),
    ));
    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();
    f.env.verify_and_clear_syncer();
    let mut optimal_job_time = optimal_start;
    assert_eq!(1, times.len());
    assert!(times.get(0) >= optimal_job_time);

    // The retry succeeds.
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));
    f.run_loop();
    f.env.verify_and_clear_syncer();
    optimal_job_time = optimal_job_time + backoff;
    assert_eq!(2, times.len());
    assert!(times.get(1) >= optimal_job_time);

    // Now let the Poll timer do its thing.
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));
    let poll = TimeDelta::from_millis(10);
    f.sched.on_received_poll_interval_update(poll);

    // The new optimal time is now, since the desired poll should have happened
    // in the past.
    optimal_job_time = f.queue.now_ticks();
    f.run_loop();
    f.env.verify_and_clear_syncer();
    assert_eq!(5, times.len());
    for i in 2..times.len() {
        assert!(times.get(i) >= optimal_job_time, "SyncShare # ({i})");
        optimal_job_time = optimal_job_time + poll;
    }

    f.stop_sync_scheduler();
    f.tear_down();
}

// Test that poll failures are treated like any other failure. They should
// result in retry with backoff.
#[test]
fn transient_poll_failure() {
    let mut f = Fixture::new();
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_millis(10));
    f.delay.get_delay_returns(TimeDelta::ZERO); // Will cause test failure if backoff is initiated.

    let times = SyncShareTimes::default();
    f.env.expect_poll(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::Always, false),
    ));
    f.env
        .expect_poll(record(&f.env, &times, Quit::Always, true));

    f.start_sync_scheduler(Time::default());

    // Run the unsuccessful poll. The failed poll should not trigger backoff.
    f.run_loop();
    assert!(f.sched.is_global_backoff());

    // Run the successful poll.
    f.run_loop();
    assert!(!f.sched.is_global_backoff());
    f.tear_down();
}

#[test]
fn type_backoff_and_successful_sync() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(long_delay());

    f.sched
        .on_received_poll_interval_update(TimeDelta::from_days(1));

    let ty = DataType::Themes;

    // Set backoff datatype.
    f.env
        .expect_normal(with_effect(partial_failure(ty), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(ty);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.backed_off_types().has(ty));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    let times = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));

    // Do a successful Sync.
    f.sched.schedule_local_nudge(DataType::History);
    f.pump_loop(); // TO get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called.

    // Timer is still running for backoff datatype after Sync success.
    assert!(f.backed_off_types().has(ty));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    f.stop_sync_scheduler();
    f.tear_down();
}

// Verify that the timer is scheduled for an unblock job after one datatype is
// unblocked, and there is another one still blocked.
#[test]
fn type_backing_off_and_failure_sync() {
    let mut f = Fixture::new();
    // The first call returns the long delay, the second the default one, and
    // the rest the long one.
    let calls = Rc::new(Cell::new(0usize));
    let counter = calls.clone();
    f.delay.get_delay_expects(move |_| {
        let index = counter.get();
        counter.set(index + 1);
        if index == 1 {
            default_delay()
        } else {
            long_delay()
        }
    });

    f.sched
        .on_received_poll_interval_update(TimeDelta::from_days(1));

    // Set a backoff datatype.
    let backed_off_type = DataType::Themes;
    f.env
        .expect_normal(with_effect(partial_failure(backed_off_type), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(backed_off_type);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.backed_off_types().has(backed_off_type));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // Set anther backoff datatype.
    let backed_off_type2 = DataType::History;
    f.env.expect_normal(with_effect(
        partial_failure(backed_off_type2),
        returns(true),
    ));

    f.sched.schedule_local_nudge(backed_off_type2);
    f.pump_loop(); // TO get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called.

    assert!(f.backed_off_types().has(backed_off_type));
    assert!(f.backed_off_types().has(backed_off_type2));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // Unblock one datatype.
    let times = SyncShareTimes::default();
    f.env.repeat_normal(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::Always, true),
    ));

    f.pump_loop(); // TO get OnTypesUnblocked called.
    f.pump_loop(); // To get TrySyncCycleJob called.

    // Timer is still scheduled for another backoff datatype.
    assert!(f.backed_off_types().has(backed_off_type));
    assert!(!f.backed_off_types().has(backed_off_type2));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn interleaved_nudges_still_restart() {
    let mut f = Fixture::new();
    f.delay.use_mock();
    // The first call returns the long delay, and no other call is expected.
    let calls = Rc::new(Cell::new(0usize));
    let counter = calls.clone();
    f.delay.get_delay_expects(move |_| {
        counter.set(counter.get() + 1);
        assert_eq!(counter.get(), 1, "GetDelay is called once");
        long_delay()
    });
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_days(1));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.pump_loop(); // To get PerformDelayedNudge called.
    assert!(!f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());

    // This is the tricky piece. We have a gap while the sync job is bouncing to
    // get onto the `pending_wakeup_timer_`, should be scheduled with no delay.
    f.sched.schedule_local_nudge(DataType::History);
    assert!(f.block_timer_is_running());
    assert_eq!(TimeDelta::ZERO, f.pending_wakeup_timer_delay());
    assert!(!f.sched.is_global_backoff());

    // Setup mock as we're about to attempt to sync.
    let times = SyncShareTimes::default();
    f.env.expect_normal(with_effect(
        super::fixture::no_effect,
        record(&f.env, &times, Quit::Always, false),
    ));
    // Triggers the THEMES TrySyncCycleJobImpl(), which we've setup to fail. Its
    // RestartWaiting won't schedule a delayed retry, as the HISTORY nudge has
    // a smaller delay. We verify this by making sure the delay is still zero.
    f.pump_loop();
    assert!(f.block_timer_is_running());
    assert_eq!(TimeDelta::ZERO, f.pending_wakeup_timer_delay());
    assert!(f.sched.is_global_backoff());

    // Triggers HISTORY PerformDelayedNudge(), which should no-op, because the
    // scheduler is in global backoff. However, it does need to setup the
    // `pending_wakeup_timer_`. The delay should be ~60 seconds, so verifying it's
    // greater than 50 should be safe.
    f.pump_loop();
    assert!(f.block_timer_is_running());
    assert!(TimeDelta::from_secs(50) < f.pending_wakeup_timer_delay());
    assert!(f.sched.is_global_backoff());
    f.tear_down();
}
