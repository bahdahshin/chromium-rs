// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Remembers when the user last interacted with each web contents, so that a
//! navigation that the user did not start can be told apart.
//!
//! Port of `chrome/browser/data_sharing/data_sharing_navigation_utils.{h,cc}`.
//!
//! The C++ keys the map by the `WebContents` address (`uintptr_t`). Here the
//! caller passes that key as `web_contents_key`. `GetInstance()` is a
//! per-thread singleton, as `NoDestructor` is on the UI thread; use
//! [`with_instance`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `kUserGestureExpirationDuration`: one second.
pub const USER_GESTURE_EXPIRATION_DURATION: TimeDelta = TimeDelta::from_millis(1000);

/// `base::DefaultClock`: the system time, and a monotonic tick clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let elapsed = START.get_or_init(Instant::now).elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `DataSharingNavigationUtils`.
pub struct DataSharingNavigationUtils {
    /// `clock_`: the clock of the interactions.
    clock: Box<dyn Clock>,
    /// `recent_interractions_map_`: the time of the last interaction of each
    /// web contents.
    recent_interactions_map: BTreeMap<usize, Time>,
}

impl Default for DataSharingNavigationUtils {
    fn default() -> Self {
        Self {
            clock: Box::new(DefaultClock),
            recent_interactions_map: BTreeMap::new(),
        }
    }
}

thread_local! {
    /// The instance of `GetInstance()`.
    static INSTANCE: RefCell<DataSharingNavigationUtils> =
        RefCell::new(DataSharingNavigationUtils::default());
}

/// `DataSharingNavigationUtils::GetInstance()`: runs `f` with the instance of
/// this thread.
pub fn with_instance<R>(f: impl FnOnce(&mut DataSharingNavigationUtils) -> R) -> R {
    INSTANCE.with(|utils| f(&mut utils.borrow_mut()))
}

impl DataSharingNavigationUtils {
    /// `set_clock_for_testing`. The clock is owned here, instead of the
    /// non-owning `base::Clock*` of the C++.
    pub fn set_clock_for_testing(&mut self, clock: Box<dyn Clock>) {
        self.clock = clock;
    }

    /// `UpdateLastUserInteractionTime`: records an interaction now. The
    /// interactions that have expired are forgotten first.
    pub fn update_last_user_interaction_time(&mut self, web_contents_key: usize) {
        let now = self.clock.now();
        self.recent_interactions_map
            .retain(|_, time| now - *time <= USER_GESTURE_EXPIRATION_DURATION);
        self.recent_interactions_map.insert(web_contents_key, now);
    }

    /// `IsLastUserInteractionExpired`: true if there was no interaction, or the
    /// last one is older than the expiration duration.
    pub fn is_last_user_interaction_expired(&self, web_contents_key: usize) -> bool {
        match self.recent_interactions_map.get(&web_contents_key) {
            None => true,
            Some(time) => self.clock.now() - *time > USER_GESTURE_EXPIRATION_DURATION,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn utils_with_clock() -> (DataSharingNavigationUtils, TestClock) {
        let clock = TestClock::default();
        let mut utils = DataSharingNavigationUtils::default();
        utils.set_clock_for_testing(Box::new(clock.clone()));
        (utils, clock)
    }

    #[test]
    fn no_interaction_is_expired() {
        let (utils, _clock) = utils_with_clock();
        assert!(utils.is_last_user_interaction_expired(1));
    }

    #[test]
    fn interaction_expires_after_the_duration() {
        let (mut utils, clock) = utils_with_clock();
        utils.update_last_user_interaction_time(1);
        clock.advance(TimeDelta::from_millis(999));
        assert!(!utils.is_last_user_interaction_expired(1));
        // The duration is compared with `>`, so exactly 1000 ms is not expired.
        clock.advance(TimeDelta::from_millis(1));
        assert!(!utils.is_last_user_interaction_expired(1));
        clock.advance(TimeDelta::from_millis(1));
        assert!(utils.is_last_user_interaction_expired(1));
    }

    #[test]
    fn each_web_contents_has_its_own_interaction() {
        let (mut utils, _clock) = utils_with_clock();
        utils.update_last_user_interaction_time(1);
        assert!(!utils.is_last_user_interaction_expired(1));
        assert!(utils.is_last_user_interaction_expired(2));
    }

    #[test]
    fn an_update_forgets_the_expired_interactions_of_others() {
        let (mut utils, clock) = utils_with_clock();
        utils.update_last_user_interaction_time(1);
        clock.advance(TimeDelta::from_millis(1500));
        utils.update_last_user_interaction_time(2);
        assert_eq!(utils.recent_interactions_map.len(), 1);
        assert!(utils.is_last_user_interaction_expired(1));
        assert!(!utils.is_last_user_interaction_expired(2));
    }

    #[test]
    fn an_update_is_renewed_for_the_same_web_contents() {
        let (mut utils, clock) = utils_with_clock();
        utils.update_last_user_interaction_time(7);
        clock.advance(TimeDelta::from_millis(900));
        utils.update_last_user_interaction_time(7);
        clock.advance(TimeDelta::from_millis(900));
        assert!(!utils.is_last_user_interaction_expired(7));
    }

    #[test]
    fn the_thread_instance_is_shared_by_calls_on_this_thread() {
        with_instance(|utils| utils.update_last_user_interaction_time(42));
        assert!(!with_instance(
            |utils| utils.is_last_user_interaction_expired(42)
        ));
    }
}
