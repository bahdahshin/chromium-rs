// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/breadcrumbs/core/breadcrumbs_status.h` and `.cc`.
//!
//! The C++ functions take a `PrefService*`. Here they take the small
//! [`BreadcrumbsPrefs`] trait, which `PrefService` implements. The C++
//! `base::Time::Now()` is [`now`]. The process-wide mode of the C++ is a static
//! atomic; the tests that change it hold [`TEST_LOCK`].

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use chromium_base::command_line::CommandLine;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_variations_s2::channel::Channel;

/// `breadcrumbs::kEnabledPref`: a Local State pref that stores whether
/// breadcrumbs is enabled, allowing it to stay enabled on the same clients
/// between sessions.
pub const ENABLED_PREF: &str = "breadcrumbs.enabled";

/// `breadcrumbs::kEnabledTimePref`: a Local State pref that stores when
/// breadcrumbs was enabled or disabled.
pub const ENABLED_TIME_PREF: &str = "breadcrumbs.enabled_time";

/// The percentage at which breadcrumbs is enabled on Canary.
const CANARY_PERCENT: i32 = 99;
/// The percentage at which breadcrumbs is enabled on Dev.
const DEV_PERCENT: i32 = 80;
/// The percentage at which breadcrumbs is enabled on Beta.
const BETA_PERCENT: i32 = 80;
/// Enable on a small portion of Stable. This rate is expected to provide enough
/// breadcrumbs data while not logging on more clients than necessary.
const STABLE_PERCENT: i32 = 5;

/// How long logging should be enabled on a client before re-randomizing.
const ENABLED_DURATION: TimeDelta = TimeDelta::from_days(30);

/// The switch that disables breadcrumbs while benchmarking.
const ENABLE_BENCHMARKING_SWITCH: &str = "enable-benchmarking";

/// Serializes the tests that change the process-wide mode.
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

/// `BreadcrumbsEnabledMode`: whether breadcrumbs is enabled from the local
/// prefs (the default and most common case) or forced to enabled or disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum BreadcrumbsEnabledMode {
    /// Breadcrumbs is enabled or disabled based on Local State prefs.
    FromLocalPrefs = 0,
    /// Breadcrumbs has been forced on, for testing.
    ForceEnabled = 1,
    /// Breadcrumbs has been forced off, for example in Chrome for Android's
    /// minimal mode.
    ForceDisabled = 2,
}

impl BreadcrumbsEnabledMode {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::ForceEnabled,
            2 => Self::ForceDisabled,
            _ => Self::FromLocalPrefs,
        }
    }
}

/// `breadcrumbs_enabled_mode`: the process-wide mode.
static BREADCRUMBS_ENABLED_MODE: AtomicU8 =
    AtomicU8::new(BreadcrumbsEnabledMode::FromLocalPrefs as u8);

fn enabled_mode() -> BreadcrumbsEnabledMode {
    BreadcrumbsEnabledMode::from_u8(BREADCRUMBS_ENABLED_MODE.load(Ordering::SeqCst))
}

fn set_enabled_mode(mode: BreadcrumbsEnabledMode) {
    BREADCRUMBS_ENABLED_MODE.store(mode as u8, Ordering::SeqCst);
}

/// `base::CommandLine::ForCurrentProcess()`, from the arguments of the
/// process.
fn command_line_for_current_process() -> &'static CommandLine {
    static COMMAND_LINE: LazyLock<CommandLine> = LazyLock::new(|| {
        let args: Vec<String> = std::env::args().collect();
        CommandLine::from_argv(args.iter().map(String::as_str))
    });
    &COMMAND_LINE
}

thread_local! {
    /// The time that [`now`] returns on this thread, when a test sets it.
    static NOW_FOR_TESTING: Cell<Option<Time>> = const { Cell::new(None) };
}

/// `base::Time::Now()`. A test can fix the time with [`ScopedTimeForTesting`],
/// as a mock clock does in the C++ tests.
pub fn now() -> Time {
    if let Some(time) = NOW_FOR_TESTING.with(Cell::get) {
        return time;
    }
    let micros = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_micros())
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// Fixes the time that [`now`] returns on this thread, until dropped.
pub struct ScopedTimeForTesting {
    previous: Option<Time>,
}

impl ScopedTimeForTesting {
    /// Makes [`now`] return `time` on this thread.
    pub fn new(time: Time) -> Self {
        let previous = NOW_FOR_TESTING.with(|cell| cell.replace(Some(time)));
        Self { previous }
    }
}

impl Drop for ScopedTimeForTesting {
    fn drop(&mut self) {
        NOW_FOR_TESTING.with(|cell| cell.set(self.previous));
    }
}

/// The prefs that breadcrumbs reads and writes: the operations of
/// `PrefService` that the C++ functions call.
pub trait BreadcrumbsPrefs {
    /// Whether the pref at `path` is registered (`FindPreference` is not null).
    fn is_registered(&self, path: &str) -> bool;
    /// `HasPrefPath`: whether the pref at `path` has a value set.
    fn has_pref_path(&self, path: &str) -> bool;
    /// `GetBoolean`.
    fn get_boolean(&self, path: &str) -> bool;
    /// `SetBoolean`.
    fn set_boolean(&self, path: &str, value: bool);
    /// `GetTime`.
    fn get_time(&self, path: &str) -> Time;
    /// `SetTime`.
    fn set_time(&self, path: &str, value: Time);
}

impl BreadcrumbsPrefs for PrefService {
    fn is_registered(&self, path: &str) -> bool {
        self.find_preference(path).is_some()
    }

    fn has_pref_path(&self, path: &str) -> bool {
        PrefService::has_pref_path(self, path)
    }

    fn get_boolean(&self, path: &str) -> bool {
        PrefService::get_boolean(self, path)
    }

    fn set_boolean(&self, path: &str, value: bool) {
        PrefService::set_boolean(self, path, value);
    }

    fn get_time(&self, path: &str) -> Time {
        PrefService::get_time(self, path)
    }

    fn set_time(&self, path: &str, value: Time) {
        PrefService::set_time(self, path, value);
    }
}

/// `GetRandomIsEnabled`: a random boolean for `channel`. For example, if
/// logging is enabled at 5% on `channel`, this has a 5% chance of returning
/// true.
fn get_random_is_enabled(channel: Channel) -> bool {
    let enabled_percent = match channel {
        Channel::Canary => CANARY_PERCENT,
        Channel::Dev => DEV_PERCENT,
        Channel::Beta => BETA_PERCENT,
        Channel::Stable => STABLE_PERCENT,
        Channel::Unknown => 0,
    };
    SystemRandom.int_in(1, 100) <= enabled_percent
}

/// `HasRecentBreadcrumbsPrefs`: whether `prefs` contains both breadcrumbs
/// prefs, and the timestamp is valid and newer than `ENABLED_DURATION`.
fn has_recent_breadcrumbs_prefs(prefs: &dyn BreadcrumbsPrefs) -> bool {
    if !prefs.has_pref_path(ENABLED_PREF) || !prefs.has_pref_path(ENABLED_TIME_PREF) {
        // Breadcrumbs prefs have never been set.
        return false;
    }

    let enabled_time = prefs.get_time(ENABLED_TIME_PREF);
    let now = now();
    if enabled_time > now {
        // Timestamp is in the future, so consider it invalid.
        return false;
    }

    let oldest_valid_time = now - ENABLED_DURATION;
    enabled_time > oldest_valid_time
}

/// `IsEnabled(prefs, set_for_channel)`.
fn is_enabled_impl(prefs: Option<&dyn BreadcrumbsPrefs>, set_for_channel: Option<Channel>) -> bool {
    match enabled_mode() {
        BreadcrumbsEnabledMode::ForceEnabled => true,
        BreadcrumbsEnabledMode::ForceDisabled => false,
        BreadcrumbsEnabledMode::FromLocalPrefs => {
            // `prefs` can be null or unregistered in tests, and can be null in
            // Chrome for Android's minimal mode. In these cases, breadcrumbs
            // should be disabled for the entire session. Also, breadcrumbs
            // should be disabled while benchmarking, to reflect the typical
            // client experience.
            let Some(prefs) = prefs else {
                set_enabled_mode(BreadcrumbsEnabledMode::ForceDisabled);
                return false;
            };
            if !prefs.is_registered(ENABLED_PREF)
                || !prefs.is_registered(ENABLED_TIME_PREF)
                || command_line_for_current_process().has_switch(ENABLE_BENCHMARKING_SWITCH)
            {
                set_enabled_mode(BreadcrumbsEnabledMode::ForceDisabled);
                return false;
            }

            if let Some(channel) = set_for_channel {
                // Keep breadcrumbs consistently enabled or disabled on a given
                // client for `ENABLED_DURATION`. If breadcrumbs has been enabled
                // or disabled in prefs more recently than that, use the existing
                // setting.
                if has_recent_breadcrumbs_prefs(prefs) {
                    return prefs.get_boolean(ENABLED_PREF);
                }
                // Re-randomize if breadcrumbs was enabled or disabled too long
                // ago. This either enables or disables breadcrumbs for
                // `ENABLED_DURATION`.
                let is_enabled = get_random_is_enabled(channel);
                prefs.set_boolean(ENABLED_PREF, is_enabled);
                prefs.set_time(ENABLED_TIME_PREF, now());
            }
            prefs.get_boolean(ENABLED_PREF)
        }
    }
}

/// `breadcrumbs::IsEnabled(prefs)`: whether breadcrumbs logging is enabled.
/// Note that if metrics consent was not provided, this returns true but
/// breadcrumbs will not actually be uploaded or persisted to disk. If `prefs`
/// is `None`, breadcrumbs is disabled for the entire session.
pub fn is_enabled(prefs: Option<&dyn BreadcrumbsPrefs>) -> bool {
    is_enabled_impl(prefs, None)
}

/// `breadcrumbs::MaybeEnableBasedOnChannel`: enables or disables breadcrumbs
/// by chance. Returns true if it was enabled, and false if it was disabled.
/// Breadcrumbs is enabled at the following rates:
/// * 99% on Canary
/// * 80% on Dev
/// * 80% on Beta
/// * 5% on Stable
pub fn maybe_enable_based_on_channel(
    prefs: Option<&dyn BreadcrumbsPrefs>,
    channel: Channel,
) -> bool {
    is_enabled_impl(prefs, Some(channel))
}

/// `breadcrumbs::RegisterPrefs`: registers the Local State prefs used by
/// breadcrumbs.
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(ENABLED_PREF, false, 0);
    registry.register_time_pref(ENABLED_TIME_PREF, Time::default(), 0);
}

/// `breadcrumbs::ScopedEnableBreadcrumbsForTesting`: forces
/// [`is_enabled`] to return true while it exists. Returns breadcrumbs to its
/// default state once dropped.
pub struct ScopedEnableBreadcrumbsForTesting;

impl ScopedEnableBreadcrumbsForTesting {
    /// Forces breadcrumbs on.
    pub fn new() -> Self {
        set_enabled_mode(BreadcrumbsEnabledMode::ForceEnabled);
        Self
    }
}

impl Default for ScopedEnableBreadcrumbsForTesting {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedEnableBreadcrumbsForTesting {
    fn drop(&mut self) {
        set_enabled_mode(BreadcrumbsEnabledMode::FromLocalPrefs);
    }
}

/// The prefs of a test: a store of values, where a pref is registered by
/// [`FakePrefs::register`] and has a value once it is set. Stands for the
/// `TestingPrefServiceSimple` of the C++ tests.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct FakePrefs {
    registered: std::cell::RefCell<std::collections::BTreeSet<String>>,
    values: std::cell::RefCell<std::collections::BTreeMap<String, chromium_base::value::Value>>,
}

#[cfg(test)]
impl FakePrefs {
    /// Registers the breadcrumbs prefs, as [`register_prefs`] does.
    pub(crate) fn register(&self) {
        let mut registered = self.registered.borrow_mut();
        registered.insert(ENABLED_PREF.to_string());
        registered.insert(ENABLED_TIME_PREF.to_string());
    }
}

#[cfg(test)]
impl BreadcrumbsPrefs for FakePrefs {
    fn is_registered(&self, path: &str) -> bool {
        self.registered.borrow().contains(path)
    }

    fn has_pref_path(&self, path: &str) -> bool {
        self.values.borrow().contains_key(path)
    }

    fn get_boolean(&self, path: &str) -> bool {
        matches!(
            self.values.borrow().get(path),
            Some(chromium_base::value::Value::Bool(true))
        )
    }

    fn set_boolean(&self, path: &str, value: bool) {
        self.values
            .borrow_mut()
            .insert(path.to_string(), chromium_base::value::Value::Bool(value));
    }

    fn get_time(&self, path: &str) -> Time {
        match self.values.borrow().get(path) {
            Some(chromium_base::value::Value::Double(micros)) => {
                Time::UNIX_EPOCH + TimeDelta::from_micros(*micros as i64)
            }
            _ => Time::default(),
        }
    }

    fn set_time(&self, path: &str, value: Time) {
        let micros = (value - Time::UNIX_EPOCH).in_micros();
        self.values.borrow_mut().insert(
            path.to_string(),
            chromium_base::value::Value::Double(micros as f64),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `BreadcrumbsStatusTest`: the fixture with the prefs and the mock time.
    struct Fixture {
        prefs: FakePrefs,
        // The time of the tests: `base::Time::Now()` of the mock clock.
        _time: ScopedTimeForTesting,
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl Fixture {
        fn new() -> Self {
            let lock = TEST_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let prefs = FakePrefs::default();
            prefs.register();
            set_enabled_mode(BreadcrumbsEnabledMode::FromLocalPrefs);
            let time = ScopedTimeForTesting::new(Time::UNIX_EPOCH + TimeDelta::from_days(20_000));
            assert!(!is_enabled(Some(&prefs)));
            Self {
                prefs,
                _time: time,
                _lock: lock,
            }
        }

        fn set_breadcrumbs_enabled_prefs(&self, is_enabled: bool, enabled_time: Time) {
            self.prefs.set_boolean(ENABLED_PREF, is_enabled);
            self.prefs.set_time(ENABLED_TIME_PREF, enabled_time);
        }

        /// Asserts that breadcrumbs' status is `expected_is_enabled`, and that its
        /// "enabled" and "enabled_time" prefs are set to `expected_is_enabled` and
        /// `expected_enabled_time`.
        fn expect_breadcrumbs_status_is(
            &self,
            expected_is_enabled: bool,
            expected_enabled_time: Time,
        ) {
            assert_eq!(expected_is_enabled, is_enabled(Some(&self.prefs)));
            assert_eq!(expected_is_enabled, self.prefs.get_boolean(ENABLED_PREF));
            assert_eq!(
                expected_enabled_time,
                self.prefs.get_time(ENABLED_TIME_PREF)
            );
        }
    }

    /// Tests that the ScopedEnableBreadcrumbsForTesting object enables breadcrumbs
    /// while it is in scope, and returns it to its default state when deleted.
    #[test]
    fn scoped_enable_for_testing() {
        let fixture = Fixture::new();
        {
            let _scoped_breadcrumbs_enabled = ScopedEnableBreadcrumbsForTesting::new();
            assert!(is_enabled(Some(&fixture.prefs)));
        }
        assert!(!is_enabled(Some(&fixture.prefs)));
    }

    /// Tests that if breadcrumbs is enabled in user prefs and the prefs' timestamp
    /// is current, breadcrumbs will be enabled without changing the prefs.
    #[test]
    fn enabled_from_prefs() {
        let fixture = Fixture::new();
        let enabled_time = now() - TimeDelta::from_minutes(1);
        fixture.set_breadcrumbs_enabled_prefs(true, enabled_time);
        maybe_enable_based_on_channel(Some(&fixture.prefs), Channel::Unknown);
        fixture.expect_breadcrumbs_status_is(true, enabled_time);
    }

    /// Tests that if breadcrumbs is disabled in user prefs and the prefs' timestamp
    /// is current, breadcrumbs will be disabled without changing the prefs.
    #[test]
    fn disabled_from_prefs() {
        let fixture = Fixture::new();
        let disabled_time = now() - TimeDelta::from_minutes(1);
        fixture.set_breadcrumbs_enabled_prefs(false, disabled_time);
        maybe_enable_based_on_channel(Some(&fixture.prefs), Channel::Unknown);
        fixture.expect_breadcrumbs_status_is(false, disabled_time);
    }

    /// Tests that if breadcrumbs is enabled in user prefs but the prefs' timestamp
    /// has expired, the prefs will be overwritten and the timestamp updated.
    #[test]
    fn overwrite_expired_prefs() {
        let fixture = Fixture::new();
        let expired_time = now() - TimeDelta::from_days(31);
        fixture.set_breadcrumbs_enabled_prefs(true, expired_time);
        maybe_enable_based_on_channel(Some(&fixture.prefs), Channel::Unknown);
        fixture.expect_breadcrumbs_status_is(false, now());
    }

    /// Tests that if breadcrumbs is enabled in user prefs but the prefs' timestamp
    /// is in the future, the prefs will be overwritten and the timestamp updated.
    #[test]
    fn overwrite_invalid_prefs() {
        let fixture = Fixture::new();
        let invalid_time = now() + TimeDelta::from_days(5);
        fixture.set_breadcrumbs_enabled_prefs(true, invalid_time);
        maybe_enable_based_on_channel(Some(&fixture.prefs), Channel::Unknown);
        fixture.expect_breadcrumbs_status_is(false, now());
    }

    /// Tests that if breadcrumbs' user prefs have not been set, the prefs will be
    /// written and the timestamp set to the current time.
    #[test]
    fn overwrite_missing_prefs() {
        let fixture = Fixture::new();
        assert!(!fixture.prefs.has_pref_path(ENABLED_PREF));
        assert!(!fixture.prefs.has_pref_path(ENABLED_TIME_PREF));
        maybe_enable_based_on_channel(Some(&fixture.prefs), Channel::Unknown);
        fixture.expect_breadcrumbs_status_is(false, now());
    }
}
