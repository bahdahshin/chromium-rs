// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/stream/info_card_tracker.{h,cc}`.
//!
//! `InfoCardTracker` keeps, per info card type, how often the card was viewed,
//! clicked and dismissed. The states are stored in the profile prefs as base64
//! strings of the serialized `InfoCardTrackingState` protos.
//!
//! The C++ `base::Time::Now()` is the clock of the current task queue, as in
//! `trusted_vault_request`. Tests move it forward with `advance`.

use chromium_base::strings::{base64_decode, base64_encode, string_to_int};
use chromium_base::time::{Clock, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::feed::core::proto::v2::wire::info_card::InfoCardTrackingState;
use chromium_proto::wire::Message;
use components_feed_s1::feedstore_util::{from_timestamp_millis, to_timestamp_millis};
use components_metrics_s2::feed::core::common::pref_names::INFO_CARD_STATES;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s6::config::get_feed_config;
use components_trusted_vault_s3::trusted_vault_request::current_default_task_queue;

/// `InfoCardTypeToString`: the key of a card type in the prefs dictionary.
fn info_card_type_to_string(info_card_type: i32) -> String {
    info_card_type.to_string()
}

/// `compareInfoCardTrackingState`: orders the states by type.
fn compare_info_card_tracking_state(
    i1: &InfoCardTrackingState,
    i2: &InfoCardTrackingState,
) -> std::cmp::Ordering {
    i1.r#type().cmp(&i2.r#type())
}

/// `GetAdjustedViewTimestamp`: moves a view timestamp by the adjustment, then
/// keeps it between the server time and the end of the content's lifetime.
/// The additions wrap, as the C++ `int64_t` arithmetic does on overflow.
fn get_adjusted_view_timestamp(
    view_timestamp: i64,
    server_timestamp: i64,
    timestamp_adjustment: i64,
) -> i64 {
    let mut view_timestamp = view_timestamp.wrapping_add(timestamp_adjustment);

    // Ensure that the view timestamp does not get earlier than the server.
    if view_timestamp < server_timestamp {
        view_timestamp = server_timestamp;
    }

    // Ensure that the view timestamp does not exceed the lifetime of the content.
    let max_timestamp =
        server_timestamp.wrapping_add(get_feed_config().content_expiration_threshold.in_millis());
    if view_timestamp > max_timestamp {
        view_timestamp = max_timestamp;
    }

    view_timestamp
}

/// `DecodeFromBase64SerializedString`. On an invalid base64 string the state is
/// empty. On a parse error the fields read before the error are kept, as
/// `ParseFromString` leaves them in C++.
fn decode_from_base64_serialized_string(base64_serialized_state: &str) -> InfoCardTrackingState {
    let mut state = InfoCardTrackingState::default();
    let Some(serialized_state) = base64_decode(base64_serialized_state) else {
        return state;
    };
    // A parse error stops the merge. The fields merged so far stay in `state`.
    let _ = state.merge_partial(&serialized_state);
    state
}

/// `InfoCardTracker`. Keeps a pointer to the profile prefs, which must outlive
/// the tracker.
pub struct InfoCardTracker<'a> {
    profile_prefs: &'a PrefService,
}

impl<'a> InfoCardTracker<'a> {
    /// `InfoCardTracker::InfoCardTracker`.
    pub fn new(profile_prefs: &'a PrefService) -> Self {
        Self { profile_prefs }
    }

    /// `InfoCardTracker::GetAllStates`. Returns the states of all tracked info
    /// cards, sorted by type, with the view timestamps moved to the server's
    /// clock. `server_timestamp` and `client_timestamp` are in milliseconds
    /// from the epoch.
    pub fn get_all_states(
        &self,
        server_timestamp: i64,
        client_timestamp: i64,
    ) -> Vec<InfoCardTrackingState> {
        let mut states = Vec::new();
        let value = self.profile_prefs.get_value(INFO_CARD_STATES);
        if let Some(dict) = value.as_dict() {
            let timestamp_adjustment = server_timestamp.wrapping_sub(client_timestamp);
            for (key, pair_value) in dict {
                let Some(info_card_type) = string_to_int::<i32>(key) else {
                    continue;
                };
                let Some(base64_serialized_state) = pair_value.as_str() else {
                    continue;
                };
                let mut state = decode_from_base64_serialized_string(base64_serialized_state);
                state.r#type = Some(info_card_type);
                if let Some(first) = state.first_view_timestamp {
                    state.first_view_timestamp = Some(get_adjusted_view_timestamp(
                        first,
                        server_timestamp,
                        timestamp_adjustment,
                    ));
                }
                if let Some(last) = state.last_view_timestamp {
                    state.last_view_timestamp = Some(get_adjusted_view_timestamp(
                        last,
                        server_timestamp,
                        timestamp_adjustment,
                    ));
                }
                states.push(state);
            }
        }
        // The C++ uses `std::sort`, which does not keep the order of equal
        // types. Two keys can give the same type, for example "1" and "01", and
        // then this sort keeps the key order.
        states.sort_by(compare_info_card_tracking_state);
        states
    }

    /// `InfoCardTracker::OnViewed`. Counts a view, unless the last view was
    /// less than `minimum_view_interval_seconds` ago.
    pub fn on_viewed(&self, info_card_type: i32, minimum_view_interval_seconds: i32) {
        let now = current_default_task_queue().now();
        let mut state = self.get_state(info_card_type);
        if let Some(last) = state.last_view_timestamp {
            if now - from_timestamp_millis(last)
                < TimeDelta::from_secs(i64::from(minimum_view_interval_seconds))
            {
                return;
            }
        }
        state.view_count = Some(state.view_count().wrapping_add(1));
        if state.first_view_timestamp.is_none() {
            state.first_view_timestamp = Some(to_timestamp_millis(now));
        }
        state.last_view_timestamp = Some(to_timestamp_millis(now));
        self.set_state(info_card_type, &state);
    }

    /// `InfoCardTracker::OnClicked`.
    pub fn on_clicked(&self, info_card_type: i32) {
        let mut state = self.get_state(info_card_type);
        state.click_count = Some(state.click_count().wrapping_add(1));
        self.set_state(info_card_type, &state);
    }

    /// `InfoCardTracker::OnDismissed`.
    pub fn on_dismissed(&self, info_card_type: i32) {
        let mut state = self.get_state(info_card_type);
        state.explicitly_dismissed_count = Some(state.explicitly_dismissed_count().wrapping_add(1));
        self.set_state(info_card_type, &state);
    }

    /// `InfoCardTracker::ResetState`.
    pub fn reset_state(&self, info_card_type: i32) {
        self.set_state(info_card_type, &InfoCardTrackingState::default());
    }

    /// `InfoCardTracker::ClearAllStates`.
    pub fn clear_all_states(&self) {
        self.profile_prefs.clear_pref(INFO_CARD_STATES);
    }

    /// `InfoCardTracker::GetState`.
    fn get_state(&self, info_card_type: i32) -> InfoCardTrackingState {
        let all_states: Dict = self.profile_prefs.get_dict(INFO_CARD_STATES);
        match all_states.get(&info_card_type_to_string(info_card_type)) {
            Some(Value::String(base64_serialized_state)) => {
                decode_from_base64_serialized_string(base64_serialized_state)
            }
            Some(_) => {
                // The C++ `FindString` finds only string values. Other values
                // give the default state, as a missing key does.
                InfoCardTrackingState::default()
            }
            None => InfoCardTrackingState::default(),
        }
    }

    /// `InfoCardTracker::SetState`.
    fn set_state(&self, info_card_type: i32, state: &InfoCardTrackingState) {
        // The serialized proto is not UTF-8, so it is base64 encoded before it
        // is written to the prefs.
        let serialized_state = state.encode();
        let mut updated_states = self.profile_prefs.get_dict(INFO_CARD_STATES);
        updated_states.insert(
            info_card_type_to_string(info_card_type),
            Value::String(base64_encode(&serialized_state)),
        );
        self.profile_prefs
            .set_dict(INFO_CARD_STATES, updated_states);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::time::Time;
    use chromium_proto::components::feed::core::proto::v2::wire::info_card::InfoCardType;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    /// The minimum time between two counted views, in seconds.
    const MINIMUM_VIEW_INTERVAL_SECONDS: i32 = 5 * 60;
    const ENOUGH_TIME: TimeDelta = TimeDelta::from_secs(5 * 60);
    const NOT_ENOUGH_TIME: TimeDelta = TimeDelta::from_secs(5 * 60 - 60);
    const TEST_INFO_CARD_TYPE1: i32 = InfoCardType::INFO_CARD_MAIN_PRIVACY_NOTICE.0;
    const TEST_INFO_CARD_TYPE2: i32 = InfoCardType::INFO_CARD_YOUTUBE_PRIVACY_NOTICE.0;

    /// A user pref store that keeps its values in memory, as
    /// `TestingPrefServiceSimple` does in C++. The fixture in `components-prefs-s2`
    /// is only for that crate's tests.
    #[derive(Default)]
    struct InMemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for InMemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for InMemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn report_sub_values_changed(
            &self,
            _key: &str,
            _paths: &BTreeSet<Vec<String>>,
            _flags: u32,
        ) {
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for InMemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `InfoCardTrackerTest::SetUp`: the profile prefs with the info card
    /// states registered, and the clock moved off zero.
    fn make_profile_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            INFO_CARD_STATES,
            Value::Dict(Dict::new()),
            0,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(InMemoryPrefStore::default())));
        factory.create(registry)
    }

    fn now() -> Time {
        current_default_task_queue().now()
    }

    fn advance_clock(delta: TimeDelta) {
        current_default_task_queue().fast_forward_by(delta);
    }

    fn timestamp_now() -> i64 {
        to_timestamp_millis(now())
    }

    fn state(
        info_card_type: i32,
        view_count: Option<i32>,
        click_count: Option<i32>,
        explicitly_dismissed_count: Option<i32>,
        first_view_timestamp: Option<i64>,
        last_view_timestamp: Option<i64>,
    ) -> InfoCardTrackingState {
        InfoCardTrackingState {
            r#type: Some(info_card_type),
            view_count,
            click_count,
            explicitly_dismissed_count,
            first_view_timestamp,
            last_view_timestamp,
            ..Default::default()
        }
    }

    /// A fresh fixture: the prefs, with the clock set one day after zero.
    fn setup() -> Rc<PrefService> {
        // Make sure current time isn't zero.
        advance_clock(TimeDelta::from_days(1));
        make_profile_prefs()
    }

    #[test]
    fn initial_empty_state() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        assert!(tracker.get_all_states(0, 0).is_empty());
    }

    #[test]
    fn view_count() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        let initial_timestamp = timestamp_now();
        let mut view_timestamp = initial_timestamp;
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        let mut expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(1),
            None,
            None,
            Some(view_timestamp),
            Some(view_timestamp),
        );
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![expected_state.clone()]
        );

        // Not enough time. The view count does not increase.
        advance_clock(NOT_ENOUGH_TIME);
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![expected_state.clone()]
        );

        // Enough time. The view count increases.
        advance_clock(ENOUGH_TIME - NOT_ENOUGH_TIME);
        view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        expected_state.view_count = Some(2);
        expected_state.last_view_timestamp = Some(view_timestamp);
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![expected_state]
        );
    }

    #[test]
    fn reset_state() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        let initial_timestamp = timestamp_now();
        let view_timestamp = initial_timestamp;
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        tracker.on_clicked(TEST_INFO_CARD_TYPE1);
        tracker.on_dismissed(TEST_INFO_CARD_TYPE1);
        let expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(1),
            Some(1),
            Some(1),
            Some(view_timestamp),
            Some(view_timestamp),
        );
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![expected_state]
        );

        tracker.reset_state(TEST_INFO_CARD_TYPE1);
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![state(TEST_INFO_CARD_TYPE1, None, None, None, None, None)]
        );
    }

    #[test]
    fn clear_all_states() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        let timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        tracker.on_clicked(TEST_INFO_CARD_TYPE2);
        tracker.on_dismissed(TEST_INFO_CARD_TYPE1);
        assert_eq!(tracker.get_all_states(timestamp, timestamp).len(), 2);

        tracker.clear_all_states();
        assert!(tracker.get_all_states(timestamp, timestamp).is_empty());
    }

    #[test]
    fn combo_actions() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        let initial_timestamp = timestamp_now();
        let type1_first_view_time = initial_timestamp;
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        tracker.on_clicked(TEST_INFO_CARD_TYPE1);
        tracker.on_dismissed(TEST_INFO_CARD_TYPE1);
        advance_clock(ENOUGH_TIME);
        tracker.on_clicked(TEST_INFO_CARD_TYPE2);
        tracker.on_clicked(TEST_INFO_CARD_TYPE2);
        let type2_first_view_time = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE2, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(NOT_ENOUGH_TIME);
        tracker.on_viewed(TEST_INFO_CARD_TYPE2, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(ENOUGH_TIME);
        let type1_last_view_time = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        tracker.on_clicked(TEST_INFO_CARD_TYPE1);

        let expected_state1 = state(
            TEST_INFO_CARD_TYPE1,
            Some(2),
            Some(2),
            Some(1),
            Some(type1_first_view_time),
            Some(type1_last_view_time),
        );
        let expected_state2 = state(
            TEST_INFO_CARD_TYPE2,
            Some(1),
            Some(2),
            None,
            Some(type2_first_view_time),
            Some(type2_first_view_time),
        );
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![expected_state1, expected_state2.clone()]
        );

        tracker.reset_state(TEST_INFO_CARD_TYPE1);
        assert_eq!(
            tracker.get_all_states(initial_timestamp, initial_timestamp),
            vec![
                state(TEST_INFO_CARD_TYPE1, None, None, None, None, None),
                expected_state2,
            ]
        );
    }

    #[test]
    fn adjust_view_timestamp_server_timestamp_less_than_client() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        // Make server timestamp earlier than client timestamp.
        let server_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(10));
        let client_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(2));
        let first_view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(ENOUGH_TIME);
        let last_view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);

        // The standard adjustment is made to the view timestamps.
        let adjustment = server_timestamp - client_timestamp;
        let expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(2),
            None,
            None,
            Some(first_view_timestamp + adjustment),
            Some(last_view_timestamp + adjustment),
        );
        assert_eq!(
            tracker.get_all_states(server_timestamp, client_timestamp),
            vec![expected_state]
        );
    }

    #[test]
    fn adjust_view_timestamp_client_timestamp_less_than_server() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        // Make client timestamp earlier than server timestamp.
        let client_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(10));
        let server_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(2));
        let first_view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(ENOUGH_TIME);
        let last_view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);

        // The standard adjustment is made to the view timestamps.
        let adjustment = server_timestamp - client_timestamp;
        let expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(2),
            None,
            None,
            Some(first_view_timestamp + adjustment),
            Some(last_view_timestamp + adjustment),
        );
        assert_eq!(
            tracker.get_all_states(server_timestamp, client_timestamp),
            vec![expected_state]
        );
    }

    #[test]
    fn adjust_view_timestamp_do_not_go_earlier_than_server_timestamp() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        let server_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(10));
        // Move the client timestamp to some time later, to simulate the client
        // clock going backward.
        let client_timestamp = to_timestamp_millis(now() + TimeDelta::from_hours(1));
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(ENOUGH_TIME);
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);

        // The view timestamps do not go earlier than the server timestamp.
        let expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(2),
            None,
            None,
            Some(server_timestamp),
            Some(server_timestamp),
        );
        assert_eq!(
            tracker.get_all_states(server_timestamp, client_timestamp),
            vec![expected_state]
        );
    }

    #[test]
    fn adjust_view_timestamp_do_not_go_over_content_lifetime() {
        let prefs = setup();
        let tracker = InfoCardTracker::new(&prefs);
        // Make server timestamp earlier than client timestamp.
        let server_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(10));
        let client_timestamp = timestamp_now();
        advance_clock(TimeDelta::from_minutes(2));
        let first_view_timestamp = timestamp_now();
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);
        advance_clock(get_feed_config().content_expiration_threshold + TimeDelta::from_minutes(20));
        tracker.on_viewed(TEST_INFO_CARD_TYPE1, MINIMUM_VIEW_INTERVAL_SECONDS);

        // The standard adjustment is made to the first view timestamp. The last
        // view timestamp cannot go over the lifetime of the content.
        let adjustment = server_timestamp - client_timestamp;
        let expected_state = state(
            TEST_INFO_CARD_TYPE1,
            Some(2),
            None,
            None,
            Some(first_view_timestamp + adjustment),
            Some(server_timestamp + get_feed_config().content_expiration_threshold.in_millis()),
        );
        assert_eq!(
            tracker.get_all_states(server_timestamp, client_timestamp),
            vec![expected_state]
        );
    }
}
