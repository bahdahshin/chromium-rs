// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Configuration tests of `sync_scheduler_impl_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_base_2::data_type::DataType;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{
    record, set, stop_scheduler, with_effect, Fixture, Quit, Ready, SyncShareTimes,
};

const RECONFIGURATION: SyncEnums_GetUpdatesOrigin = SyncEnums_GetUpdatesOrigin::RECONFIGURATION;

// Make sure a regular config command is scheduled fine in the absence of any
// errors.
#[test]
fn config() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, true));

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.pump_loop();
    assert_eq!(1, ready.count());
    f.tear_down();
}

// Simulate a failure and make sure the config request is retried.
#[test]
fn config_with_backing_off() {
    let mut f = Fixture::new_backoff();
    f.delay.get_delay_returns(TimeDelta::from_millis(20));

    f.start_sync_configuration();

    let times = SyncShareTimes::default();
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, false));
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, false));

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.run_loop();

    // RunLoop() will trigger a sync cycle job which will retry configuration.
    // Since ready_task was already called it shouldn't be called again.
    f.run_loop();

    f.env.verify_and_clear_syncer();

    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, true));
    f.run_loop();
    assert_eq!(1, ready.count());
    f.tear_down();
}

// Simuilate SyncSchedulerImpl::Stop being called in the middle of Configure.
// This can happen if server returns NOT_MY_BIRTHDAY.
#[test]
fn config_with_stop() {
    let mut f = Fixture::new();
    f.delay.get_delay_returns(TimeDelta::from_millis(20));

    f.start_sync_configuration();

    // Make ConfigureSyncShare call scheduler->Stop(). It is not supposed to call
    // retry_task or dereference configuration params.
    let times = SyncShareTimes::default();
    f.env.expect_configure(with_effect(
        stop_scheduler(&f.env),
        record(&f.env, &times, Quit::Always, false),
    ));

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.pump_loop();
    assert_eq!(0, ready.count());
    f.tear_down();
}

// Verify that in the absence of valid access token the command will fail.
#[test]
fn config_no_access_token() {
    let mut f = Fixture::new();
    f.env.set_cached_token(false);

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.pump_loop();
    assert_eq!(0, ready.count());
    f.tear_down();
}

// Verify that in the absence of valid access token the command will pass if
// local sync backend is used.
#[test]
fn config_no_access_token_local_sync() {
    let mut f = Fixture::new();
    f.new_scheduler_for_local_backend();
    f.env.set_cached_token(false);

    let times = SyncShareTimes::default();
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, true));

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.pump_loop();
    assert_eq!(1, ready.count());
    f.tear_down();
}

// Issue a nudge when the config has failed. Make sure both the config and
// nudge are executed.
#[test]
fn nudge_with_config_with_backing_off() {
    let mut f = Fixture::new_backoff();
    f.delay.get_delay_returns(TimeDelta::from_millis(50));

    f.start_sync_configuration();

    // Request a configure and make sure it fails.
    let times = SyncShareTimes::default();
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, false));
    let ready = Ready::default();
    let data_type = DataType::Themes;
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[data_type]), ready.task());
    f.run_loop();
    f.env.verify_and_clear_syncer();
    assert_eq!(0, ready.count());

    // Ask for a nudge while dealing with repeated configure failure.
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, false));
    f.sched.schedule_local_nudge(data_type);
    f.run_loop();
    // Note that we're not RunLoop()ing for the NUDGE we just scheduled, but
    // for the first retry attempt from the config job (after
    // waiting ~+/- 50ms).
    f.env.verify_and_clear_syncer();

    // Let the next configure retry succeed.
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, true));
    f.run_loop();

    // Now change the mode so nudge can execute.
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));
    f.start_sync_scheduler(Time::default());
    f.pump_loop();
    f.tear_down();
}

// Test nudges / polls don't run in config mode and config tasks do.
#[test]
fn configuration_mode() {
    let mut f = Fixture::new();
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_millis(15));

    f.start_sync_configuration();

    f.sched.schedule_local_nudge(DataType::History);
    f.sched.schedule_local_nudge(DataType::History);

    let times = SyncShareTimes::default();
    f.env
        .expect_configure(record(&f.env, &times, Quit::Always, true));
    let ready = Ready::default();
    f.sched
        .schedule_configuration(RECONFIGURATION, set(&[DataType::Themes]), ready.task());
    f.run_loop();

    f.env.verify_and_clear_syncer();

    // Switch to NORMAL_MODE to ensure NUDGES were properly saved and run.
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_days(1));
    let times2 = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times2, Quit::Always, true));

    f.start_sync_scheduler(Time::default());

    f.run_loop();
    f.env.verify_and_clear_syncer();
    assert_eq!(1, ready.count());
    f.tear_down();
}
