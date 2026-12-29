// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Connection status and auth error tests of `sync_scheduler_impl_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};
use components_sync_base_2::data_type::DataType;
use components_sync_s7::engine::net::server_connection_manager::ServerConnectionCode;
use net_base_s5::network_change_notifier::ConnectionType;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{
    connection_failure, record, returns, set, with_effect, Fixture, Quit, SyncShareTimes,
    RECONFIGURATION_ORIGIN,
};

// Test that starting the syncer thread without a valid connection doesn't
// break things when a connection is detected.
#[test]
fn start_when_not_connected() {
    let mut f = Fixture::new();
    f.set_server_not_reachable();
    f.env
        .expect_normal(with_effect(connection_failure, returns(false)));
    f.env.expect_normal(returns(true));
    f.start_sync_scheduler(Time::default());

    f.sched.schedule_local_nudge(DataType::Themes);
    // Should save the nudge for until after the server is reachable.
    f.queue.run_until_idle();

    f.sched.on_connection_status_change(ConnectionType::Wifi);
    f.set_server_reachable();
    f.queue.run_until_idle();
    f.tear_down();
}

// Test that when disconnect signal (CONNECTION_NONE) is received, normal sync
// share is not called.
#[test]
fn sync_share_not_called_when_disconnected() {
    let mut f = Fixture::new();
    // Set server unavailable, so SyncSchedulerImpl will try to fix connection
    // error upon OnConnectionStatusChange().
    f.set_server_not_reachable();
    f.env
        .expect_normal(with_effect(connection_failure, returns(false)));
    f.start_sync_scheduler(Time::default());

    f.sched.schedule_local_nudge(DataType::Themes);
    // The nudge fails because of the connection failure.
    f.queue.run_until_idle();

    // Simulate a disconnect signal. The scheduler should not retry the previously
    // failed nudge.
    f.sched.on_connection_status_change(ConnectionType::None);
    f.queue.run_until_idle();
    f.tear_down();
}

#[test]
fn server_connection_change_during_backoff() {
    let mut f = Fixture::new();
    f.delay.use_mock();
    f.delay.get_delay_returns(TimeDelta::ZERO);

    f.start_sync_scheduler(Time::default());
    f.set_server_not_reachable();

    f.env
        .expect_normal(with_effect(connection_failure, returns(false)));
    f.env.expect_normal(returns(true));

    f.sched.schedule_local_nudge(DataType::Themes);
    f.pump_loop(); // To get PerformDelayedNudge called.
    f.pump_loop(); // Run the nudge, that will fail and schedule a quick retry.
    assert!(f.sched.is_global_backoff());

    // Before we run the scheduled retry, trigger a server connection change.
    f.sched.on_connection_status_change(ConnectionType::Wifi);
    f.set_server_reachable();
    f.queue.run_until_idle();
    f.tear_down();
}

// Tests that there's no crash trying to run two jobs at once if the scheduler
// received extra connection status change notifications.  See crbug.com/190085.
#[test]
fn double_connection_change_during_configure() {
    let mut f = Fixture::new();
    f.env
        .repeat_configure(with_effect(connection_failure, returns(true)));
    f.start_sync_configuration();
    f.set_server_not_reachable();

    f.sched.schedule_configuration(
        RECONFIGURATION_ORIGIN,
        set(&[DataType::Themes]),
        Box::new(|| {}),
    );

    f.sched.on_connection_status_change(ConnectionType::Wifi);
    f.sched.on_connection_status_change(ConnectionType::Wifi);

    f.pump_loop(); // Run the nudge, that will fail and schedule a quick retry.
    f.tear_down();
}

#[test]
fn poll_after_auth_error() {
    let mut f = Fixture::new();
    f.sched
        .on_received_poll_interval_update(TimeDelta::from_millis(15));

    let times = SyncShareTimes::default();
    f.env
        .repeat_poll(record(&f.env, &times, Quit::AtCount(5), true));

    f.env.set_server_status(ServerConnectionCode::SyncAuthError);
    f.start_sync_scheduler(Time::default());

    // Run to wait for polling.
    f.run_loop();

    // Normally OnCredentialsUpdated runs a non-poll job, but after a poll
    // finished with an auth error, it should retry polling once more.
    f.env
        .expect_poll(record(&f.env, &times, Quit::Always, true));
    f.sched.on_credentials_updated();
    f.set_server_reachable();
    f.run_loop();
    f.stop_sync_scheduler();
    f.tear_down();
}
