// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/scheduling_unittest.cc`.
//!
//! The C++ test compares the pretty-printed JSON text. Here the dictionary is
//! compared value by value.

use super::*;
use chromium_proto::components::feed::core::proto::v2::store::{
    Metadata_StreamMetadata, Metadata_StreamMetadata_ContentLifetime,
};
use components_feed_s1::feedstore_util::metadata_for_stream;
use components_signin_s6::config::set_feed_config_for_testing;
use components_signin_s6::types::StreamKind;

/// `base::Time::UnixEpoch() + base::Hours(6)`.
fn anchor_time() -> Time {
    Time::from_origin(TimeDelta::from_micros(11_644_473_600_000_000) + TimeDelta::from_hours(6))
}

fn for_you() -> StreamType {
    StreamType::new(StreamKind::ForYou)
}

fn set_default_background_refresh_interval(interval: TimeDelta) {
    let mut config = (*get_feed_config()).clone();
    config.default_background_refresh_interval = interval;
    set_feed_config_for_testing(config);
}

fn set_content_thresholds(expiration: TimeDelta, stale: TimeDelta) {
    let mut config = (*get_feed_config()).clone();
    config.content_expiration_threshold = expiration;
    config.stale_content_threshold = stale;
    set_feed_config_for_testing(config);
}

#[test]
fn can_serialize() {
    let schedule = RequestSchedule {
        anchor_time: anchor_time(),
        refresh_offsets: vec![TimeDelta::from_hours(1), TimeDelta::from_hours(6)],
        schedule_type: RequestScheduleType::ScheduledRefresh,
    };
    let schedule_dict = request_schedule_to_dict(&schedule);
    let expected = Dict::from([
        (
            "anchor".to_string(),
            Value::String("11644495200000000".to_string()),
        ),
        (
            "offsets".to_string(),
            Value::List(vec![
                Value::String("3600000000".to_string()),
                Value::String("21600000000".to_string()),
            ]),
        ),
        ("type".to_string(), Value::Int(0)),
    ]);
    assert_eq!(expected, schedule_dict);

    let deserialized = request_schedule_from_dict(&schedule_dict);
    assert_eq!(schedule.anchor_time, deserialized.anchor_time);
    assert_eq!(schedule.refresh_offsets, deserialized.refresh_offsets);
    assert_eq!(schedule.schedule_type, deserialized.schedule_type);
}

#[test]
fn get_schedule_type() {
    let mut schedule = RequestSchedule {
        anchor_time: anchor_time(),
        refresh_offsets: vec![TimeDelta::from_hours(1), TimeDelta::from_hours(6)],
        schedule_type: RequestScheduleType::ScheduledRefresh,
    };
    assert_eq!(
        RequestScheduleType::ScheduledRefresh,
        request_schedule_from_dict(&request_schedule_to_dict(&schedule)).schedule_type
    );

    schedule.schedule_type = RequestScheduleType::FeedCloseRefresh;
    let mut schedule_dict = request_schedule_to_dict(&schedule);
    assert_eq!(
        RequestScheduleType::FeedCloseRefresh,
        request_schedule_from_dict(&schedule_dict).schedule_type
    );

    // Default to kScheduledRefresh if the type isn't valid.
    schedule_dict.insert("type".to_string(), Value::Int(-1));
    assert_eq!(
        RequestScheduleType::ScheduledRefresh,
        request_schedule_from_dict(&schedule_dict).schedule_type
    );
}

#[test]
fn from_dict_rejects_damaged_offsets() {
    let schedule = RequestSchedule {
        anchor_time: anchor_time(),
        refresh_offsets: vec![TimeDelta::from_hours(1)],
        schedule_type: RequestScheduleType::FeedCloseRefresh,
    };
    let mut schedule_dict = request_schedule_to_dict(&schedule);
    // One entry that is not a time delta: the whole schedule is the default.
    schedule_dict.insert(
        "offsets".to_string(),
        Value::List(vec![
            Value::String("3600000000".to_string()),
            Value::String("not a number".to_string()),
        ]),
    );
    assert_eq!(
        RequestSchedule::default(),
        request_schedule_from_dict(&schedule_dict)
    );

    // Missing anchor: the whole schedule is the default.
    schedule_dict.remove("anchor");
    assert_eq!(
        RequestSchedule::default(),
        request_schedule_from_dict(&schedule_dict)
    );
}

/// `NextScheduledRequestTimeTest::SetUp`.
fn next_request_setup() {
    set_default_background_refresh_interval(TimeDelta::from_hours(24));
}

fn schedule_1h_6h() -> RequestSchedule {
    RequestSchedule {
        anchor_time: anchor_time(),
        refresh_offsets: vec![TimeDelta::from_hours(1), TimeDelta::from_hours(6)],
        schedule_type: RequestScheduleType::ScheduledRefresh,
    }
}

#[test]
fn next_scheduled_request_time_normal_usage() {
    next_request_setup();
    let mut schedule = schedule_1h_6h();
    // |now| is in the normal range [anchor_time, anchor_time+1hr).
    let mut now = anchor_time() + TimeDelta::from_minutes(12);
    assert_eq!(
        anchor_time() + TimeDelta::from_hours(1),
        next_scheduled_request_time(now, &mut schedule)
    );
    now = now + TimeDelta::from_hours(1);
    assert_eq!(
        anchor_time() + TimeDelta::from_hours(6),
        next_scheduled_request_time(now, &mut schedule)
    );
    now = now + TimeDelta::from_hours(6);
    assert_eq!(
        now + TimeDelta::from_hours(24),
        next_scheduled_request_time(now, &mut schedule)
    );
}

#[test]
fn now_past_request_time_skips_request() {
    next_request_setup();
    let mut schedule = schedule_1h_6h();
    let mut now = anchor_time() + TimeDelta::from_minutes(61);
    assert_eq!(
        anchor_time() + TimeDelta::from_hours(6),
        next_scheduled_request_time(now, &mut schedule)
    );
    now = now + TimeDelta::from_hours(6);
    assert_eq!(
        now + TimeDelta::from_hours(24),
        next_scheduled_request_time(now, &mut schedule)
    );
}

#[test]
fn now_past_all_request_times() {
    next_request_setup();
    let mut schedule = schedule_1h_6h();
    let now = anchor_time() + TimeDelta::from_hours(7);
    assert_eq!(
        now + TimeDelta::from_hours(24),
        next_scheduled_request_time(now, &mut schedule)
    );
}

#[test]
fn now_in_past() {
    next_request_setup();
    let mut schedule = schedule_1h_6h();
    // Since |now| is in the past, deltas are recomputed using |now|.
    let now = anchor_time() - TimeDelta::from_minutes(12);
    assert_eq!(
        now + TimeDelta::from_hours(1),
        next_scheduled_request_time(now, &mut schedule)
    );
    assert_eq!(now, schedule.anchor_time);
}

#[test]
fn now_in_far_future() {
    next_request_setup();
    let mut schedule = schedule_1h_6h();
    // Since |now| is in the far future, deltas are recomputed using |now|.
    let now = anchor_time() + TimeDelta::from_days(12);
    assert_eq!(
        now + TimeDelta::from_hours(1),
        next_scheduled_request_time(now, &mut schedule)
    );
    assert_eq!(now, schedule.anchor_time);
}

/// `ContentLifetimeTest`: the fixture with its metadata.
struct ContentLifetimeFixture {
    metadata: Metadata,
}

const DEFAULT_CONTENT_EXPIRATION: TimeDelta = TimeDelta::from_hours(24);
const DEFAULT_STALE_CONTENT_THRESHOLD: TimeDelta = TimeDelta::from_hours(4);
const DEFAULT_SUBSCRIPTIONLESS_CONTENT_EXPIRATION: TimeDelta = TimeDelta::from_days(14);

impl ContentLifetimeFixture {
    fn new() -> ContentLifetimeFixture {
        set_content_thresholds(DEFAULT_CONTENT_EXPIRATION, DEFAULT_STALE_CONTENT_THRESHOLD);
        let mut metadata = Metadata::default();
        // The stream entry of SetUp.
        let _ = metadata_for_stream(&mut metadata, &for_you());
        ContentLifetimeFixture { metadata }
    }

    fn set_content_lifetime(&mut self, stale_age_ms: i64, invalid_age_ms: i64) {
        let sm: &mut Metadata_StreamMetadata = metadata_for_stream(&mut self.metadata, &for_you());
        sm.content_lifetime = Some(Metadata_StreamMetadata_ContentLifetime {
            stale_age_ms,
            invalid_age_ms,
            ..Default::default()
        });
    }

    fn set_stale_age(&mut self, stale_age: TimeDelta) {
        self.set_content_lifetime(stale_age.in_millis(), 0);
    }

    fn set_invalid_age(&mut self, invalid_age: TimeDelta) {
        self.set_content_lifetime(0, invalid_age.in_millis());
    }

    fn should_wait(&self, content_age: TimeDelta) -> bool {
        should_wait_for_new_content(&self.metadata, &for_you(), content_age)
    }

    fn invalid(&self, content_age: TimeDelta) -> bool {
        content_invalid_from_age(&self.metadata, &for_you(), content_age)
    }
}

/// `WithEpsilon`.
fn with_epsilon(duration: TimeDelta) -> TimeDelta {
    duration + TimeDelta::from_millis(1)
}

#[test]
fn should_wait_for_new_content_default_threshold() {
    let fixture = ContentLifetimeFixture::new();
    assert!(!fixture.should_wait(DEFAULT_STALE_CONTENT_THRESHOLD));
    assert!(fixture.should_wait(with_epsilon(DEFAULT_STALE_CONTENT_THRESHOLD)));
    assert!(fixture.should_wait(TimeDelta::from_hours(5)));
    assert!(!fixture.should_wait(TimeDelta::from_hours(3)));
    // If the web feed onboarding feature is turned off, then we should return
    // true even if the user is not subscribed.
    assert!(fixture.should_wait(TimeDelta::from_days(8)));
    assert!(fixture.should_wait(TimeDelta::from_days(6)));
}

#[test]
fn should_wait_for_new_content_server_threshold_valid() {
    let mut fixture = ContentLifetimeFixture::new();
    fixture.set_stale_age(TimeDelta::from_minutes(60));
    assert!(fixture.should_wait(TimeDelta::from_minutes(61)));
    assert!(!fixture.should_wait(TimeDelta::from_minutes(59)));
}

#[test]
fn should_wait_for_new_content_server_threshold_invalid() {
    let mut fixture = ContentLifetimeFixture::new();
    // We ignore stale ages greater than the default.
    assert!(fixture.should_wait(with_epsilon(DEFAULT_STALE_CONTENT_THRESHOLD)));
    fixture.set_stale_age(DEFAULT_STALE_CONTENT_THRESHOLD + TimeDelta::from_minutes(1));
    assert!(fixture.should_wait(with_epsilon(DEFAULT_STALE_CONTENT_THRESHOLD)));

    // We ignore zero durations.
    fixture.set_stale_age(TimeDelta::from_days(0));
    assert!(!fixture.should_wait(DEFAULT_STALE_CONTENT_THRESHOLD));
    assert!(fixture.should_wait(with_epsilon(DEFAULT_STALE_CONTENT_THRESHOLD)));

    // We ignore negative durations.
    fixture.set_stale_age(TimeDelta::from_days(-1));
    assert!(!fixture.should_wait(DEFAULT_STALE_CONTENT_THRESHOLD));
    assert!(fixture.should_wait(with_epsilon(DEFAULT_STALE_CONTENT_THRESHOLD)));
}

#[test]
fn content_invalid_from_age_default_threshold() {
    let fixture = ContentLifetimeFixture::new();
    assert!(!fixture.invalid(DEFAULT_CONTENT_EXPIRATION));
    assert!(fixture.invalid(DEFAULT_CONTENT_EXPIRATION + TimeDelta::from_millis(1)));
    assert!(fixture.invalid(TimeDelta::from_hours(25)));
    assert!(!fixture.invalid(TimeDelta::from_hours(23)));
}

#[test]
fn content_invalid_from_age_server_threshold_valid() {
    let mut fixture = ContentLifetimeFixture::new();
    fixture.set_invalid_age(TimeDelta::from_minutes(60));
    assert!(fixture.invalid(TimeDelta::from_minutes(61)));
    assert!(!fixture.invalid(TimeDelta::from_minutes(59)));
}

#[test]
fn content_invalid_from_age_server_threshold_invalid() {
    let mut fixture = ContentLifetimeFixture::new();
    // We ignore stale ages greater than the default.
    assert!(fixture.invalid(with_epsilon(DEFAULT_CONTENT_EXPIRATION)));
    fixture.set_invalid_age(DEFAULT_CONTENT_EXPIRATION + TimeDelta::from_minutes(1));
    assert!(fixture.invalid(with_epsilon(DEFAULT_CONTENT_EXPIRATION)));

    // We ignore zero durations.
    fixture.set_invalid_age(TimeDelta::from_days(0));
    assert!(!fixture.invalid(DEFAULT_CONTENT_EXPIRATION));
    assert!(fixture.invalid(with_epsilon(DEFAULT_SUBSCRIPTIONLESS_CONTENT_EXPIRATION)));

    // We ignore negative durations.
    fixture.set_invalid_age(TimeDelta::from_days(-1));
    assert!(!fixture.invalid(DEFAULT_CONTENT_EXPIRATION));
    assert!(fixture.invalid(with_epsilon(DEFAULT_CONTENT_EXPIRATION)));
}
