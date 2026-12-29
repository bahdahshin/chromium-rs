// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Polling tests of `sync_scheduler_impl_unittest.cc`.

use chromium_base::time::{Clock, Time, TimeDelta};
use services_on_device_model_s3::sync_cycle::Delegate;

use super::fixture::{
    record, returns, update_poll_interval, with_effect, Fixture, Quit, SyncShareTimes,
};

// Test that polling works as expected.
#[test]
fn polling() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    let poll_interval = TimeDelta::from_millis(30);
    f.sched.on_received_poll_interval_update(poll_interval);

    let optimal_start = f.queue.now_ticks() + poll_interval;
    f.start_sync_scheduler(Time::default());

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll_interval);
    f.tear_down();
}

#[test]
fn should_poll_on_browser_startup() {
    let mut f = Fixture::new();
    f.env.expect_poll(returns(true));

    // The last polling request happened longer ago than the polling period.
    f.start_sync_scheduler(f.queue.now() - TimeDelta::from_hours(24));

    // Waits for all the scheduled tasks to finish. If the poll request would be
    // delayed, PollSyncShare() wouldn't be called because it requires posting
    // another task (see SyncSchedulerImpl::TrySyncCycleJob).
    f.stop_sync_scheduler();
    f.tear_down();
}

// Test that polling gets the intervals from the provided context.
#[test]
fn should_use_initial_poll_interval_from_context() {
    let mut f = Fixture::new();
    let poll_interval = TimeDelta::from_millis(30);
    f.env.set_poll_interval(poll_interval);
    f.rebuild();

    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    let optimal_start = f.queue.now_ticks() + poll_interval;
    f.start_sync_scheduler(Time::default());

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll_interval);
    f.tear_down();
}

// Test that we reuse the previous poll time on startup, triggering the first
// poll based on when the last one happened. Subsequent polls should have the
// normal delay.
#[test]
fn polling_persistence() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    // Use a large poll interval that wouldn't normally get hit on its own for
    // some time yet.
    let poll_interval = TimeDelta::from_millis(500);
    f.sched.on_received_poll_interval_update(poll_interval);

    // Set the start time to now, as the poll was overdue.
    let optimal_start = f.queue.now_ticks();
    f.start_sync_scheduler(f.queue.now() - poll_interval);

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll_interval);
    f.tear_down();
}

// Test that if the persisted poll is in the future, it's ignored (the case
// where the local time has been modified).
#[test]
fn polling_persistence_bad_clock() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    let poll_interval = TimeDelta::from_millis(30);
    f.sched.on_received_poll_interval_update(poll_interval);

    // Set the start time to `poll_interval` in the future.
    let optimal_start = f.queue.now_ticks() + poll_interval;
    f.start_sync_scheduler(f.queue.now() + TimeDelta::from_minutes(10));

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll_interval);
    f.tear_down();
}

// Test that polling intervals are updated when needed.
#[test]
fn poll_interval_update() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    let poll1 = TimeDelta::from_millis(120);
    let poll2 = TimeDelta::from_millis(30);
    f.sched.on_received_poll_interval_update(poll1);
    f.env
        .expect_poll(with_effect(update_poll_interval(poll2), returns(true)));
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    let optimal_start = f.queue.now_ticks() + poll1 + poll2;
    f.start_sync_scheduler(Time::default());

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll2);
    f.tear_down();
}
