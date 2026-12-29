// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Nudge scheduling tests of `sync_scheduler_impl_unittest.cc`.

use std::collections::BTreeMap;

use chromium_base::time::{Clock, Time, TimeDelta};
use components_sync_base_2::data_type::DataType;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::SyncScheduler;

use super::fixture::{record, Fixture, Quit, SyncShareTimes};

#[test]
fn nudge() {
    let mut f = Fixture::new();
    let times = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));

    f.start_sync_scheduler(Time::default());

    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();

    f.env.verify_and_clear_syncer();

    // Make sure a second, later, nudge is unaffected by first (no coalescing).
    let times2 = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times2, Quit::Always, true));
    f.sched.schedule_local_nudge(DataType::History);
    f.run_loop();
    f.tear_down();
}

#[test]
fn nudge_for_disabled_type() {
    let mut f = Fixture::new();
    f.start_sync_scheduler(Time::default());
    f.sched
        .schedule_local_nudge(DataType::HistoryDeleteDirectives);

    // The user enables a custom passphrase at this point, so
    // HISTORY_DELETE_DIRECTIVES gets disabled.
    f.disconnect_data_type(DataType::HistoryDeleteDirectives);
    assert!(!f.env.connected().has(DataType::HistoryDeleteDirectives));

    // There should be no sync cycle.
    f.pump_loop();
    f.tear_down();
}

#[test]
fn nudge_coalescing() {
    let mut f = Fixture::new();
    f.start_sync_scheduler(Time::default());

    let times = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));
    let optimal_time = f.queue.now_ticks() + super::fixture::default_delay();
    f.sched.schedule_local_nudge(DataType::Themes);
    f.sched.schedule_local_nudge(DataType::History);
    f.run_loop();

    assert_eq!(1, times.len());
    assert!(times.get(0) >= optimal_time);

    f.env.verify_and_clear_syncer();

    let times2 = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times2, Quit::Always, true));
    f.sched.schedule_local_nudge(DataType::Themes);
    f.run_loop();
    f.tear_down();
}

#[test]
fn nudge_coalescing_with_different_timings() {
    let mut f = Fixture::new();
    f.start_sync_scheduler(Time::default());

    let times = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times, Quit::Always, true));

    // Create a huge time delay.
    let delay = TimeDelta::from_days(1);

    let mut delay_map = BTreeMap::new();
    delay_map.insert(DataType::Themes, delay);
    f.sched.on_received_custom_nudge_delays(&delay_map);
    f.sched.schedule_local_nudge(DataType::Themes);
    f.sched.schedule_local_nudge(DataType::History);

    let min_time = f.queue.now_ticks();
    let max_time = f.queue.now_ticks() + delay;

    f.run_loop();
    f.env.verify_and_clear_syncer();

    // Make sure the sync happened at the right time.
    assert_eq!(1, times.len());
    assert!(times.get(0) >= min_time);
    assert!(times.get(0) <= max_time);
    f.tear_down();
}

#[test]
fn nudge_with_states() {
    let mut f = Fixture::new();
    f.start_sync_scheduler(Time::default());

    let times1 = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times1, Quit::Always, true));
    f.sched
        .set_has_pending_invalidations(DataType::Themes, true);
    f.sched.schedule_invalidation_nudge(DataType::Themes);
    f.run_loop();

    f.env.verify_and_clear_syncer();

    // Make sure a second, later, nudge is unaffected by first (no coalescing).
    let times2 = SyncShareTimes::default();
    f.env
        .expect_normal(record(&f.env, &times2, Quit::Always, true));
    f.sched
        .set_has_pending_invalidations(DataType::History, true);
    f.sched.schedule_invalidation_nudge(DataType::History);
    f.run_loop();
    f.tear_down();
}
