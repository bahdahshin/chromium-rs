// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/sb_update_protocol_manager.{h,cc}`.
//!
//! `SBUpdateProtocolManager` keeps the schedule of the database updates and
//! the state of the last response. The protocol managers that derive from it
//! in C++ implement the pure virtual methods, which are the trait
//! [`UpdateProtocolHooks`] here. The C++ class is not thread-safe, so the
//! `SEQUENCE_CHECKER` is not ported: the owner uses it on one thread.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_UpdateInfo as UpdateInfo;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s4::sb_protocol_manager_util::StoreStateMap;
use components_safe_browsing_s6::histograms::histograms;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `kTimerStartIntervalSecMin`.
pub const TIMER_START_INTERVAL_SEC_MIN: i32 = 60;
/// `kTimerStartIntervalSecMax`.
pub const TIMER_START_INTERVAL_SEC_MAX: i32 = 300;
/// `kTimerStartIntervalSecMinFastUpdate`.
pub const TIMER_START_INTERVAL_SEC_MIN_FAST_UPDATE: i32 = 10;
/// `kTimerStartIntervalSecMaxFastUpdate`.
pub const TIMER_START_INTERVAL_SEC_MAX_FAST_UPDATE: i32 = 20;
/// `kTimerUpdateWaitSecMax`: 15 minutes.
pub const TIMER_UPDATE_WAIT_SEC_MAX: i64 = 15 * 60;

/// `safe_browsing::switches::kSbFastInitialListsUpdate`.
const SB_FAST_INITIAL_LISTS_UPDATE: &str = "safebrowsing-fast-initial-lists-update";

/// `GetTimerStartIntervalSecMin()`: the fast update interval when the command
/// line has the switch. `command_line` is `None` when the process command line
/// is not initialized.
fn timer_start_interval_sec_min(command_line: Option<&CommandLine>) -> i32 {
    if command_line.is_some_and(|line| line.has_switch(SB_FAST_INITIAL_LISTS_UPDATE)) {
        TIMER_START_INTERVAL_SEC_MIN_FAST_UPDATE
    } else {
        TIMER_START_INTERVAL_SEC_MIN
    }
}

/// `GetTimerStartIntervalSecMax()`.
fn timer_start_interval_sec_max(command_line: Option<&CommandLine>) -> i32 {
    if command_line.is_some_and(|line| line.has_switch(SB_FAST_INITIAL_LISTS_UPDATE)) {
        TIMER_START_INTERVAL_SEC_MAX_FAST_UPDATE
    } else {
        TIMER_START_INTERVAL_SEC_MAX
    }
}

/// The virtual methods of `SBUpdateProtocolManager`, which the protocol
/// managers that derive from it implement.
pub trait UpdateProtocolHooks {
    /// `ScheduleNextUpdate`: schedules the next update without backoff.
    fn schedule_next_update(&mut self, store_state_map: Box<StoreStateMap>);

    /// `ResetUpdateErrors`: resets the update error state for backoff timing.
    fn reset_update_errors(&mut self);

    /// `GetNextBackOffInterval`: updates the backoff state for an error and
    /// returns the next backoff interval.
    fn get_next_back_off_interval(&mut self) -> TimeDelta;

    /// `RecordProtocolSpecificNextUpdateInterval`: records the interval of the
    /// protocol.
    fn record_protocol_specific_next_update_interval(&mut self, interval: TimeDelta);
}

/// `base::OneShotTimer`, as this file uses it: whether the timer is running.
/// The protocol managers start the timer.
pub trait OneShotTimer {
    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

/// The real clock: `base::Time::Now()` and `base::TimeTicks::Now()`.
#[derive(Debug)]
pub struct SystemClock {
    start: std::time::Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let micros = i64::try_from(self.start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `Time::InMillisecondsSinceUnixEpoch()`: 0 for a null time, as the C++ keeps,
/// and otherwise the milliseconds since the Unix epoch.
fn in_millis_since_unix_epoch(time: Time) -> i64 {
    if time.is_null() {
        0
    } else {
        (time - Time::UNIX_EPOCH).in_millis()
    }
}

/// `SBUpdateProtocolManager`: the schedule of the safe browsing list updates.
pub struct SBUpdateProtocolManager {
    /// `last_response_code_`: the network response code of the last update.
    pub last_response_code: i32,
    /// `next_update_interval_`: the time after which the next update request may
    /// be sent. It is a random interval from 60 to 300 seconds at start, or from
    /// 10 to 20 seconds with the fast update switch. The server can change it.
    pub next_update_interval: TimeDelta,
    /// `next_update_time_`: when the next update is scheduled. It is valid only
    /// while the update timer runs.
    pub next_update_time: Option<Time>,
    /// `config_`: the config of the client that makes the requests.
    pub config: SbProtocolConfig,
    /// `url_loader_factory_`: the factory of the network requests.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// `request_`: the pending update request. It is canceled when it is
    /// dropped, as the C++ loader is.
    pub request: Option<Box<dyn SimpleURLLoader>>,
    /// `update_timer_`: the timer that sets up the next update request.
    pub update_timer: Box<dyn OneShotTimer>,
    /// `last_response_time_`: when a response was last received. Null when none
    /// was received.
    pub last_response_time: Time,
    /// The clock of the times that the manager reads.
    clock: Rc<dyn Clock>,
}

/// `network::SimpleURLLoader`, as this file holds it: a pending request. The
/// request ends when the loader is dropped.
pub trait SimpleURLLoader {}

impl SBUpdateProtocolManager {
    /// `SBUpdateProtocolManager(url_loader_factory, config)`. The C++ takes the
    /// random interval from `base::RandIntInclusive` and the fast update switch
    /// from the process command line. Here both come in as arguments, and
    /// `command_line` is `None` when the process command line is not
    /// initialized. The C++ schedules no updates here.
    pub fn new(
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        config: SbProtocolConfig,
        random: &dyn Random,
        command_line: Option<&CommandLine>,
        clock: Rc<dyn Clock>,
        update_timer: Box<dyn OneShotTimer>,
    ) -> Self {
        let interval = random.int_in(
            timer_start_interval_sec_min(command_line),
            timer_start_interval_sec_max(command_line),
        );
        Self {
            last_response_code: 0,
            next_update_interval: TimeDelta::from_secs(i64::from(interval)),
            next_update_time: None,
            config,
            url_loader_factory,
            request: None,
            update_timer,
            last_response_time: Time::default(),
            clock,
        }
    }

    /// `IsUpdateScheduled()`: whether the update timer runs.
    pub fn is_update_scheduled(&self) -> bool {
        self.update_timer.is_running()
    }

    /// `GetNextUpdateInterval(back_off)`: the time until the next update. With
    /// `back_off`, the interval comes from the backoff of the protocol. The time
    /// that the callback spent since the last response is not waited for. When
    /// the callback took longer than the interval, the next update has no delay.
    ///
    /// # Panics
    ///
    /// Panics if the update interval is negative, as the C++ `CHECK` does.
    pub fn get_next_update_interval(
        &mut self,
        hooks: &mut dyn UpdateProtocolHooks,
        back_off: bool,
    ) -> TimeDelta {
        assert!(self.next_update_interval >= TimeDelta::default());
        let mut next = self.next_update_interval;
        if back_off {
            next = hooks.get_next_back_off_interval();
        }
        histograms().record("SafeBrowsing.SBUpdate.NextUpdateInterval", next.in_millis());
        hooks.record_protocol_specific_next_update_interval(next);
        if !self.last_response_time.is_null() {
            // The callback spent some time updating the database, including disk
            // I/O. Do not wait that extra time.
            let callback_time = self.clock.now() - self.last_response_time;
            if callback_time < next {
                next -= callback_time;
            } else {
                // If the callback took too long, schedule the next update with no
                // delay.
                next = TimeDelta::default();
            }
        }
        next
    }

    /// `CollectUpdateInfo(update_info)`: sets the status code, the last update
    /// time and the next update time, when they are known.
    pub fn collect_update_info(&self, update_info: &mut UpdateInfo) {
        if self.last_response_code != 0 {
            update_info.network_status_code = Some(self.last_response_code);
        }
        let last_millis = in_millis_since_unix_epoch(self.last_response_time);
        if last_millis != 0 {
            update_info.last_update_time_millis = Some(last_millis as u64);
        }
        if let Some(next_update_time) = self.next_update_time {
            let next_millis = in_millis_since_unix_epoch(next_update_time);
            update_info.next_update_time_millis = Some(next_millis as u64);
        }
    }

    /// `RecordNetworkTimeHistograms(protocol_histogram_name, request_start_time)`:
    /// records how long the request took, in the histogram of the protocol and in
    /// `SafeBrowsing.SBUpdate.Network.Time`.
    pub fn record_network_time_histograms(
        &self,
        protocol_histogram_name: &str,
        request_start_time: TimeTicks,
    ) {
        let request_duration = self.clock.now_ticks() - request_start_time;
        histograms().record(protocol_histogram_name, request_duration.in_millis());
        histograms().record(
            "SafeBrowsing.SBUpdate.Network.Time",
            request_duration.in_millis(),
        );
    }

    /// `last_response_time()`: when a response was last received.
    pub fn last_response_time(&self) -> &Time {
        &self.last_response_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};

    use components_safe_browsing_s6::histograms::histograms as shared_histograms;

    /// A random source that always returns `value`, through `next_u64`.
    struct FixedRandom(u64);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            self.0
        }
    }

    struct FakeTimer(Rc<Cell<bool>>);

    impl OneShotTimer for FakeTimer {
        fn is_running(&self) -> bool {
            self.0.get()
        }
    }

    /// The protocol hooks of a test. They return a fixed backoff and record
    /// what they were told.
    #[derive(Default)]
    struct Hooks {
        backoff: TimeDelta,
        reported: RefCell<Vec<TimeDelta>>,
        scheduled: Cell<bool>,
    }

    impl UpdateProtocolHooks for Hooks {
        fn schedule_next_update(&mut self, _store_state_map: Box<StoreStateMap>) {
            self.scheduled.set(true);
        }

        fn reset_update_errors(&mut self) {}

        fn get_next_back_off_interval(&mut self) -> TimeDelta {
            self.backoff
        }

        fn record_protocol_specific_next_update_interval(&mut self, interval: TimeDelta) {
            self.reported.borrow_mut().push(interval);
        }
    }

    fn manager(
        random_value: u64,
        command_line: Option<&CommandLine>,
        clock: Rc<chromium_base::time::TestClock>,
        running: bool,
    ) -> SBUpdateProtocolManager {
        SBUpdateProtocolManager::new(
            None,
            SbProtocolConfig::new("test", false, "", ""),
            &FixedRandom(random_value),
            command_line,
            clock,
            Box::new(FakeTimer(Rc::new(Cell::new(running)))),
        )
    }

    fn test_clock() -> Rc<chromium_base::time::TestClock> {
        Rc::new(chromium_base::time::TestClock::default())
    }

    #[test]
    fn interval_is_a_random_number_of_seconds_in_the_range() {
        // The random number 0 gives the lowest interval, 240 the highest, since
        // the range has 241 values.
        let low = manager(0, None, test_clock(), false);
        assert_eq!(low.next_update_interval, TimeDelta::from_secs(60));
        let high = manager(240, None, test_clock(), false);
        assert_eq!(high.next_update_interval, TimeDelta::from_secs(300));
    }

    #[test]
    fn fast_update_switch_gives_the_fast_range() {
        let line = CommandLine::from_argv(["chrome", "--safebrowsing-fast-initial-lists-update"]);
        // The fast range is 10 to 20 seconds, so 10 values.
        let low = manager(0, Some(&line), test_clock(), false);
        assert_eq!(low.next_update_interval, TimeDelta::from_secs(10));
        let high = manager(10, Some(&line), test_clock(), false);
        assert_eq!(high.next_update_interval, TimeDelta::from_secs(20));
        // Without the switch, the range is the usual one.
        let other = CommandLine::from_argv(["chrome"]);
        let usual = manager(0, Some(&other), test_clock(), false);
        assert_eq!(usual.next_update_interval, TimeDelta::from_secs(60));
    }

    #[test]
    fn is_update_scheduled_follows_the_timer() {
        let running = manager(0, None, test_clock(), true);
        assert!(running.is_update_scheduled());
        let stopped = manager(0, None, test_clock(), false);
        assert!(!stopped.is_update_scheduled());
    }

    #[test]
    fn next_interval_without_a_response_is_not_shortened() {
        let mut hooks = Hooks::default();
        let mut manager = manager(0, None, test_clock(), false);
        let next = manager.get_next_update_interval(&mut hooks, false);
        assert_eq!(next, TimeDelta::from_secs(60));
        assert_eq!(*hooks.reported.borrow(), vec![TimeDelta::from_secs(60)]);
        assert_eq!(
            shared_histograms()
                .samples("SafeBrowsing.SBUpdate.NextUpdateInterval")
                .last(),
            Some(&60_000)
        );
    }

    #[test]
    fn back_off_uses_the_protocol_backoff() {
        let mut hooks = Hooks {
            backoff: TimeDelta::from_secs(7),
            ..Hooks::default()
        };
        let mut manager = manager(0, None, test_clock(), false);
        let next = manager.get_next_update_interval(&mut hooks, true);
        assert_eq!(next, TimeDelta::from_secs(7));
        assert_eq!(*hooks.reported.borrow(), vec![TimeDelta::from_secs(7)]);
    }

    #[test]
    fn callback_time_is_taken_off_the_interval() {
        let clock = test_clock();
        let mut hooks = Hooks::default();
        let mut manager = manager(0, None, clock.clone(), false);
        manager.last_response_time = clock.now();
        clock.advance(TimeDelta::from_secs(20));
        let next = manager.get_next_update_interval(&mut hooks, false);
        assert_eq!(next, TimeDelta::from_secs(40));
    }

    #[test]
    fn a_callback_that_took_too_long_gives_no_delay() {
        let clock = test_clock();
        let mut hooks = Hooks::default();
        let mut manager = manager(0, None, clock.clone(), false);
        manager.last_response_time = clock.now();
        clock.advance(TimeDelta::from_secs(90));
        let next = manager.get_next_update_interval(&mut hooks, false);
        assert_eq!(next, TimeDelta::default());
    }

    #[test]
    fn collect_update_info_sets_known_fields() {
        let clock = test_clock();
        let mut manager = manager(0, None, clock.clone(), false);
        let mut info = UpdateInfo::default();
        manager.collect_update_info(&mut info);
        // A null last response time gives no field, since its milliseconds
        // since the Unix epoch are 0 in C++.
        assert_eq!(info.network_status_code, None);
        assert_eq!(info.last_update_time_millis, None);
        assert_eq!(info.next_update_time_millis, None);

        manager.last_response_code = 200;
        manager.last_response_time = Time::UNIX_EPOCH + TimeDelta::from_secs(5);
        manager.next_update_time = Some(Time::UNIX_EPOCH + TimeDelta::from_secs(9));
        let mut info = UpdateInfo::default();
        manager.collect_update_info(&mut info);
        assert_eq!(info.network_status_code, Some(200));
        assert_eq!(info.last_update_time_millis, Some(5_000));
        assert_eq!(info.next_update_time_millis, Some(9_000));
    }

    #[test]
    fn network_time_is_recorded_under_both_names() {
        let clock = test_clock();
        let manager = manager(0, None, clock.clone(), false);
        let start = clock.now_ticks();
        clock.advance(TimeDelta::from_millis(250));
        manager.record_network_time_histograms("SafeBrowsing.TestProtocol.Time", start);
        assert_eq!(
            shared_histograms()
                .samples("SafeBrowsing.TestProtocol.Time")
                .last(),
            Some(&250)
        );
        assert_eq!(
            shared_histograms()
                .samples("SafeBrowsing.SBUpdate.Network.Time")
                .last(),
            Some(&250)
        );
    }

    #[test]
    fn schedule_next_update_is_a_hook() {
        let mut hooks = Hooks::default();
        hooks.schedule_next_update(Box::new(StoreStateMap::new()));
        assert!(hooks.scheduled.get());
    }
}
