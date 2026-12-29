// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Propagated access token tests of `sync_scheduler_impl_unittest.cc`.

use chromium_base::time::{Clock, Time, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::DataType;
use components_sync_s7::engine::net::server_connection_manager::ServerConnectionCode;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{
    expect_token, record, set, valid_token, FetchAction, Fixture, Quit, Ready, SyncShareTimes,
    RECONFIGURATION_ORIGIN,
};
use crate::sync_scheduler_impl::SchedulerEnvironment;

#[test]
fn propagated_access_token_in_nudge() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::RunNow(valid_token(
        &f.queue,
        "propagated_access_token",
    )));
    f.rebuild_with_fetcher();
    f.sched.force_short_nudge_delay_for_test();

    let times = SyncShareTimes::default();
    f.env.expect_normal(expect_token(
        "propagated_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();
    f.tear_down();
}

#[test]
fn coalesce_in_flight_access_token_requests() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::Hold);
    f.rebuild_with_fetcher();
    f.sched.force_short_nudge_delay_for_test();

    let times = SyncShareTimes::default();
    f.env.expect_normal(expect_token(
        "propagated_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.fast_forward_by(TimeDelta::from_millis(10));
    let pending = f
        .env
        .take_pending_fetch()
        .expect("the access token request is pending");

    // Verify that FetchAccessToken was called once and will not be called again.
    assert_eq!(1, f.env.fetch_calls());

    // Schedule additional nudges while the access token request is pending.
    // FetchAccessToken should not be called again.
    f.sched.schedule_local_nudge(DataType::History);
    f.sched.schedule_local_nudge(DataType::Bookmarks);
    assert_eq!(1, f.env.fetch_calls());

    // Fulfilling the token request should trigger a single sync cycle.
    pending(valid_token(&f.queue, "propagated_access_token"));
    assert_eq!(1, times.len());
    f.tear_down();
}

#[test]
fn propagated_access_token_in_configuration() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::RunNow(valid_token(
        &f.queue,
        "propagated_config_access_token",
    )));
    f.rebuild_with_fetcher();

    let times = SyncShareTimes::default();
    f.env.expect_configure(expect_token(
        "propagated_config_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.start_sync_configuration();

    let ready = Ready::default();
    f.sched.schedule_configuration(
        RECONFIGURATION_ORIGIN,
        set(&[DataType::Themes]),
        ready.task(),
    );
    f.pump_loop();
    assert_eq!(1, ready.count());
    f.tear_down();
}

#[test]
fn propagated_access_token_in_poll() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::RunNow(valid_token(
        &f.queue,
        "propagated_poll_access_token",
    )));
    f.rebuild_with_fetcher();

    let times = SyncShareTimes::default();
    f.env.expect_poll(expect_token(
        "propagated_poll_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.start_sync_scheduler(f.queue.now() - TimeDelta::from_hours(24));
    f.pump_loop();
    f.tear_down();
}

#[test]
fn stop_cancels_in_flight_access_token_fetch() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::Hold);
    f.rebuild_with_fetcher();
    f.sched.force_short_nudge_delay_for_test();

    // EXPECT_CALL(*syncer(), NormalSyncShare).Times(0): no step is set.

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.fast_forward_by(TimeDelta::from_millis(10));
    let pending = f
        .env
        .take_pending_fetch()
        .expect("the access token request is pending");

    // Stop scheduler while the token fetch is in flight.
    f.sched.stop();

    // Fulfill the callback after Stop(). Because weak pointers are invalidated
    // and pending_access_token_request_backoff_ is reset in Stop(), this should
    // be a no-op.
    pending(valid_token(&f.queue, "test_access_token"));

    f.queue.run_until_idle();
    f.tear_down();
}

#[test]
fn no_cached_access_token() {
    let mut f = Fixture::new();
    f.set_propagated_token(false);

    // Clear cached access token in connection manager.
    f.env.set_cached_token(false);
    assert!(!SchedulerEnvironment::has_cached_access_token(&f.env));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.pump_loop();
    f.tear_down();
}

#[test]
fn can_run_job_without_cached_access_token() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env.push_fetch(FetchAction::RunNow(valid_token(
        &f.queue,
        "propagated_access_token",
    )));
    f.rebuild_with_fetcher();
    f.sched.force_short_nudge_delay_for_test();

    let times = SyncShareTimes::default();
    f.env.expect_normal(expect_token(
        "propagated_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();
    f.tear_down();
}

#[test]
fn skips_sync_cycle_when_fetched_access_token_invalid() {
    let mut f = Fixture::new();
    f.set_propagated_token(true);
    f.env
        .push_fetch(FetchAction::RunNow(AccessTokenInfo::default()));
    f.rebuild_with_fetcher();

    f.env
        .set_server_status(ServerConnectionCode::ServerConnectionOk);
    assert_eq!(
        ServerConnectionCode::ServerConnectionOk,
        SchedulerEnvironment::server_status(&f.env)
    );

    f.start_sync_scheduler(Time::default());
    f.sched.schedule_local_nudge(DataType::Themes);
    f.pump_loop();

    assert_eq!(
        ServerConnectionCode::ServerConnectionOk,
        SchedulerEnvironment::server_status(&f.env)
    );

    // Once valid credentials become available, `OnCredentialsUpdated()` retries
    // the pending nudge even when `server_status()` was already
    // `SERVER_CONNECTION_OK`.
    f.env.verify_and_clear_syncer();
    f.env.push_fetch(FetchAction::RunNow(valid_token(
        &f.queue,
        "valid_access_token",
    )));
    let times = SyncShareTimes::default();
    f.env.expect_normal(expect_token(
        "valid_access_token",
        record(&f.env, &times, Quit::Always, true),
    ));

    f.sched.on_credentials_updated();
    f.pump_loop();
    assert_eq!(1, times.len());
    f.tear_down();
}
