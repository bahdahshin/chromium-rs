// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Throttling and backoff of data types, from `sync_scheduler_impl_unittest.cc`.

use chromium_base::time::{Clock, Time, TimeDelta};
use components_sync_base_2::data_type::DataType;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{
    default_delay, long_delay, partial_failure, quit_with, record, returns, set, throttled,
    type_throttled, with_effect, Fixture, Quit, Ready, SyncShareTimes, RECONFIGURATION_ORIGIN,
};

// Test that no syncing occurs when throttled.
#[test]
fn throttling_does_throttle() {
    let mut f = Fixture::new();
    let poll = TimeDelta::from_millis(20);
    let throttle = TimeDelta::from_minutes(10);
    f.sched.on_received_poll_interval_update(poll);

    f.env
        .expect_configure(with_effect(throttled(throttle), returns(false)));
    // WillRepeatedly(AddFailureAndQuitLoopNow()): no configure may run now.
    f.env.repeat_configure(Box::new(|_| {
        panic!("a throttled client must not configure")
    }));

    f.start_sync_scheduler(Time::default());

    let ty = DataType::Themes;
    f.sched.schedule_local_nudge(ty);
    f.pump_loop();

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION_ORIGIN, set(&[ty]), ready.task());
    f.pump_loop();
    assert_eq!(0, ready.count());
    f.tear_down();
}

#[test]
fn throttling_expires_from_poll() {
    let mut f = Fixture::new();
    let poll = TimeDelta::from_millis(15);
    let throttle1 = TimeDelta::from_millis(150);
    f.sched.on_received_poll_interval_update(poll);

    f.env
        .expect_poll(with_effect(throttled(throttle1), returns(false)));
    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    let optimal_start = f.queue.now_ticks() + poll + throttle1;
    f.start_sync_scheduler(Time::default());

    // Run again to wait for polling.
    f.run_loop();

    f.stop_sync_scheduler();
    f.analyze_poll_run(&times, 5, optimal_start, poll);
    f.tear_down();
}

#[test]
fn throttling_expires_from_nudge() {
    let mut f = Fixture::new();
    let poll = TimeDelta::from_days(1);
    let throttle1 = TimeDelta::from_millis(150);
    f.sched.on_received_poll_interval_update(poll);

    f.env
        .expect_normal(with_effect(throttled(throttle1), returns(false)));
    f.env.expect_normal(quit_with(&f.env, true));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);

    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.sched.is_global_throttle());
    f.run_loop();
    assert!(!f.sched.is_global_throttle());

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn throttling_expires_from_configure() {
    let mut f = Fixture::new();
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_days(1));

    f.env.expect_configure(with_effect(
        throttled(TimeDelta::from_millis(150)),
        returns(false),
    ));
    f.env.expect_configure(quit_with(&f.env, true));

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched.schedule_configuration(
        RECONFIGURATION_ORIGIN,
        set(&[DataType::Themes]),
        ready.task(),
    );
    f.pump_loop();
    assert_eq!(0, ready.count());
    assert!(f.sched.is_global_throttle());

    f.run_loop();
    assert!(!f.sched.is_global_throttle());

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_throttling_blocks_nudge() {
    let mut f = Fixture::new();
    let poll = TimeDelta::from_days(1);
    let throttle1 = TimeDelta::from_secs(60);
    f.sched.on_received_poll_interval_update(poll);

    let ty = DataType::Themes;

    f.env
        .expect_normal(with_effect(type_throttled(ty, throttle1), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(ty);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.throttled_types().has(ty));
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // This won't cause a sync cycle because the types are throttled.
    f.sched.schedule_local_nudge(ty);
    f.pump_loop();

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_backing_off_blocks_nudge() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(long_delay());

    let poll = TimeDelta::from_days(1);
    f.sched.on_received_poll_interval_update(poll);

    let ty = DataType::Themes;

    f.env
        .expect_normal(with_effect(partial_failure(ty), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(ty);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.backed_off_types().has(ty));
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // This won't cause a sync cycle because the types are backed off.
    f.sched.schedule_local_nudge(ty);
    f.pump_loop();

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_backing_off_will_expire() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(default_delay());

    let poll = TimeDelta::from_days(1);
    f.sched.on_received_poll_interval_update(poll);

    let ty = DataType::Themes;

    f.env
        .expect_normal(with_effect(partial_failure(ty), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(ty);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.backed_off_types().has(ty));
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    let times = SyncShareTimes::default();
    f.env
        .repeat_normal(record(&f.env, &times, Quit::Always, true));
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(!f.is_any_type_blocked());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_backing_off_and_throttling() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(long_delay());

    let poll = TimeDelta::from_days(1);
    f.sched.on_received_poll_interval_update(poll);

    let ty = DataType::Themes;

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

    let throttle1 = TimeDelta::from_millis(150);

    f.env
        .expect_normal(with_effect(throttled(throttle1), returns(false)));

    // Sync still can throttle.
    f.sched.schedule_local_nudge(DataType::History);
    f.pump_loop(); // TO get TypesUnblock called.
    f.pump_loop(); // To get TrySyncCycleJob called.

    assert!(f.backed_off_types().has(ty));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(f.sched.is_global_throttle());

    // Unthrottled client, but the backingoff datatype is still in backoff and
    // scheduled.
    f.env.expect_normal(quit_with(&f.env, true));
    f.run_loop();
    assert!(!f.sched.is_global_throttle());
    assert!(f.backed_off_types().has(ty));
    assert!(f.block_timer_is_running());

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_throttling_backing_off_blocks_nudge() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(long_delay());

    let poll = TimeDelta::from_days(1);
    let throttle = TimeDelta::from_secs(60);
    f.sched.on_received_poll_interval_update(poll);

    let throttled_type = DataType::Themes;

    f.env.expect_normal(with_effect(
        type_throttled(throttled_type, throttle),
        returns(true),
    ));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(throttled_type);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called

    let backed_off_type = DataType::History;

    f.env
        .expect_normal(with_effect(partial_failure(backed_off_type), returns(true)));

    f.sched.schedule_local_nudge(backed_off_type);

    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called

    assert!(f.throttled_types().has(throttled_type));
    assert!(f.backed_off_types().has(backed_off_type));
    assert!(f.block_timer_is_running());
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // Neither of these will cause a sync cycle because the types are throttled or
    // backed off.
    f.sched.schedule_local_nudge(throttled_type);
    f.pump_loop();
    f.sched.schedule_local_nudge(backed_off_type);
    f.pump_loop();

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_throttling_does_block_other_sources() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(default_delay());

    let poll = TimeDelta::from_days(1);
    let throttle1 = TimeDelta::from_secs(60);
    f.sched.on_received_poll_interval_update(poll);

    let throttled_type = DataType::Themes;

    f.env.expect_normal(with_effect(
        type_throttled(throttled_type, throttle1),
        returns(true),
    ));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(throttled_type);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.throttled_types().has(throttled_type));
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // Ignore invalidations for throttled types.
    f.sched.schedule_invalidation_nudge(throttled_type);
    f.pump_loop();

    // Ignore refresh requests for throttled types.
    f.sched
        .schedule_local_refresh_request(set(&[throttled_type]));
    f.pump_loop();

    f.env.verify_and_clear_syncer();

    // Local nudges for non-throttled types will trigger a sync.
    let times = SyncShareTimes::default();
    f.env
        .repeat_normal(record(&f.env, &times, Quit::Always, true));
    f.sched.schedule_local_nudge(DataType::Preferences);
    f.run_loop();
    f.env.verify_and_clear_syncer();

    f.stop_sync_scheduler();
    f.tear_down();
}

#[test]
fn type_backing_off_does_block_other_sources() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(long_delay());

    let poll = TimeDelta::from_days(1);
    f.sched.on_received_poll_interval_update(poll);

    let backed_off_type = DataType::Themes;

    f.env
        .expect_normal(with_effect(partial_failure(backed_off_type), returns(true)));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(backed_off_type);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // To get TrySyncCycleJob called
    assert!(f.backed_off_types().has(backed_off_type));
    assert!(!f.sched.is_global_backoff());
    assert!(!f.sched.is_global_throttle());

    // Ignore invalidations for backed off types.
    f.sched.schedule_invalidation_nudge(backed_off_type);
    f.pump_loop();

    // Ignore refresh requests for backed off types.
    f.sched
        .schedule_local_refresh_request(set(&[backed_off_type]));
    f.pump_loop();

    f.env.verify_and_clear_syncer();

    // Local nudges for non-backed off types will trigger a sync.
    let times = SyncShareTimes::default();
    f.env
        .repeat_normal(record(&f.env, &times, Quit::Always, true));
    f.sched.schedule_local_nudge(DataType::Preferences);
    f.run_loop();
    f.env.verify_and_clear_syncer();

    f.stop_sync_scheduler();
    f.tear_down();
}
