// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/feedstore_util_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::feed::core::proto::v2::store::Metadata;
use components_signin_s6::config::get_feed_config;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::StreamKind;

use crate::feedstore_util::{
    get_next_action_id, get_session_id_expiry_time, maybe_update_session_id, set_session_id,
    stream_key, stream_type_from_key, FOR_YOU_STREAM_KEY,
};

fn expiry_time_1() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_hours(2)
}

fn token1() -> String {
    "token1".to_string()
}

fn token2() -> String {
    "token2".to_string()
}

#[test]
fn set_session_id_test() {
    let mut metadata = Metadata::default();
    // Verify that directly calling SetSessionId works as expected.
    set_session_id(&mut metadata, token1(), expiry_time_1());
    assert_eq!(token1(), metadata.session_id().token);
    assert_eq!(expiry_time_1(), get_session_id_expiry_time(&metadata));
}

#[test]
fn maybe_update_session_id_test() {
    // The C++ uses a mock clock. Here the time is given.
    let now = Time::UNIX_EPOCH + TimeDelta::from_days(10_000);
    let mut metadata = Metadata::default();
    set_session_id(&mut metadata, token1(), expiry_time_1());

    // Updating the token with nullopt is a NOP.
    maybe_update_session_id(&mut metadata, None, now);
    assert_eq!(token1(), metadata.session_id().token);

    // Updating the token with the same value is a NOP.
    maybe_update_session_id(&mut metadata, Some(token1()), now);
    assert_eq!(token1(), metadata.session_id().token);

    // Updating the token with a different value resets the token and assigns a
    // new expiry time.
    maybe_update_session_id(&mut metadata, Some(token2()), now);
    assert_eq!(token2(), metadata.session_id().token);
    assert_eq!(
        now + get_feed_config().session_id_max_age,
        get_session_id_expiry_time(&metadata)
    );

    // Updating the token with the empty string clears its value.
    maybe_update_session_id(&mut metadata, Some(String::new()), now);
    assert!(metadata.session_id().token.is_empty());
    assert!(get_session_id_expiry_time(&metadata).is_null());
}

#[test]
fn get_next_action_id_test() {
    let mut metadata = Metadata::default();
    assert_eq!(1, get_next_action_id(&mut metadata).get_unsafe_value());
    assert_eq!(2, get_next_action_id(&mut metadata).get_unsafe_value());
}

#[test]
fn stream_type_from_id() {
    let for_you = StreamType::new(StreamKind::ForYou);
    assert_eq!(stream_key(&for_you), FOR_YOU_STREAM_KEY);
    assert!(stream_type_from_key(&stream_key(&for_you)).is_for_you());
    assert_eq!(stream_type_from_key("z"), StreamType::default());
}

#[test]
#[should_panic(expected = "only the For You stream has a key")]
fn stream_type_from_id_unknown_stream_key_is_not_reached() {
    // EXPECT_NOTREACHED_DEATH(StreamKey(unknown)) in the C++.
    let _ = stream_key(&StreamType::default());
}
