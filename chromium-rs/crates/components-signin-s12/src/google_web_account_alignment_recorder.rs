// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/google_web_account_alignment_recorder.{h,cc}`.
//!
//! The recorder tracks active UTC days per Google account on Google domain
//! HTTPS URLs over a rolling 28-day window. The C++ class observes
//! `IdentityManager`, reads and writes prefs, uses a `PersistentRepeatingTimer`,
//! and emits histograms through `ProfileMetricsService`. Those collaborators are
//! taken as the traits of this module, with exactly the calls the recorder makes.
//! The C++ `WeakPtr` is modelled by holding a `Weak` reference to the recorder
//! and by a generation counter that `StopDailyMetricsTimer` advances.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_signin_s1::signin_pref_names::{
    GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
    GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK, GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY,
};
use google_apis_common_s1::time_util::utc_midnight;
use google_apis_gaia_s1::gaia_auth_util::are_emails_same;
use google_apis_gaia_s1::gaia_id::GaiaId;
use net_base_s1::url_util::get_value_for_key_in_query;
use url_s2::gurl::GURL;

/// Which signed-in account had the most active UTC days on Google domain URLs
/// over the last 28 days.
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoogleWebMostActiveAccount {
    NoUsage = 0,
    PrimaryAccount = 1,
    SwitchingCandidate = 2,
    OtherAccount = 3,
}

/// `kMaxValue`.
pub const GOOGLE_WEB_MOST_ACTIVE_ACCOUNT_MAX_VALUE: i32 =
    GoogleWebMostActiveAccount::OtherAccount as i32;

/// `base::Seconds(30)`: how long to wait for an in-flight preview refresh.
pub const SWITCHING_CANDIDATE_FETCH_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// The C++ `base::Time()`, the null time.
const NULL_TIME: Time = Time::from_origin(TimeDelta::ZERO);
/// `PrefRegistry::NO_REGISTRATION_FLAGS`.
const NO_REGISTRATION_FLAGS: u32 = 0;

const ROLLING_WINDOW_DAYS: i32 = 28;
// Stored as an `int` in prefs, so the bitmask must fit in a non-negative `int`.
const MASK_28_DAYS: u32 = (1u32 << ROLLING_WINDOW_DAYS as u32) - 1;
const ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX: i32 = ROLLING_WINDOW_DAYS + 1;
const DAILY_METRICS_INTERVAL: TimeDelta = TimeDelta::from_hours(24);
// RFC 5321 maximum email address length, bounding untrusted `authuser=` values
// before email canonicalization and cookie-jar comparison.
const MAX_AUTHUSER_EMAIL_LENGTH: usize = 254;

/// An account of the cookie jar, as the recorder reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieJarAccount {
    pub email: String,
    pub gaia_id: GaiaId,
    pub signed_out: bool,
}

/// The account preview preference that the switching candidate is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountPreviewPreference {
    pub gaia_id: GaiaId,
}

/// The `PrimaryAccountChangeEvent::Type` for `ConsentLevel::kSignin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryAccountChangeType {
    None,
    Set,
    Cleared,
}

/// The identity calls the recorder makes on `IdentityManager`.
pub trait IdentityView {
    /// `HasPrimaryAccount(ConsentLevel::kSignin)`.
    fn has_primary_account(&self) -> bool;
    /// `GetPrimaryAccountInfo(ConsentLevel::kSignin).gaia`.
    fn primary_gaia_id(&self) -> GaiaId;
    /// `AreRefreshTokensLoaded()`.
    fn refresh_tokens_loaded(&self) -> bool;
    /// `GetAccountsWithRefreshTokens()`, the gaia IDs.
    fn accounts_with_refresh_tokens(&self) -> Vec<GaiaId>;
    /// `GetCachedAccountsInCookieJar().GetAllAccounts()`, including signed-out
    /// entries, in cookie jar order.
    fn cached_cookie_jar_accounts(&self) -> Vec<CookieJarAccount>;
    /// `GetCachedAccountsInCookieJar().GetValidSignedInAccounts()`.
    fn cached_valid_signed_in_accounts(&self) -> Vec<CookieJarAccount>;
}

/// The Google URL checks that `google_util` and `gaia` provide.
pub trait GoogleUrlChecks {
    /// `IsGoogleDomainUrl(url, ALLOW_SUBDOMAIN, DISALLOW_NON_STANDARD_PORTS)`.
    fn is_google_domain_url(&self, url: &GURL) -> bool;
    /// `gaia::HasGaiaHost(url)`.
    fn has_gaia_host(&self, url: &GURL) -> bool;
    /// `google_util::IsGoogleSearchUrl(url)`.
    fn is_google_search_url(&self, url: &GURL) -> bool;
    /// `google_util::IsGoogleHomePageUrl(url)`.
    fn is_google_home_page_url(&self, url: &GURL) -> bool;
}

/// The prefs that the recorder reads and writes: the profile prefs, and the
/// per-account active-day state of `SigninPrefs`.
pub trait AlignmentPrefs {
    fn get_integer(&self, path: &str) -> i32;
    fn set_integer(&self, path: &str, value: i32);
    fn get_time(&self, path: &str) -> Time;
    fn set_time(&self, path: &str, value: Time);
    fn clear_pref(&self, path: &str);
    /// `SigninPrefs::GetGoogleWebActiveDaysBitmask(gaia_id)`.
    fn google_web_active_days_bitmask(&self, gaia_id: &GaiaId) -> i32;
    /// `SigninPrefs::GetGoogleWebLastActiveDay(gaia_id)`.
    fn google_web_last_active_day(&self, gaia_id: &GaiaId) -> Option<Time>;
    /// `SigninPrefs::SetGoogleWebActiveDays(gaia_id, bitmask, last_active_day)`.
    fn set_google_web_active_days(&self, gaia_id: &GaiaId, bitmask: i32, last_active_day: Time);
}

/// `signin::PersistentRepeatingTimer`: a timer whose last run is stored in a
/// pref. The returned handle stops the timer when it is dropped.
pub trait PersistentTimerFactory {
    fn start(&self, pref_path: &str, interval: TimeDelta, task: Box<dyn Fn()>) -> Box<dyn Any>;
}

/// The part of `AccountPreviewDataService` that the recorder uses.
pub trait AccountPreviewSource {
    /// `GetPreferredAccountForSwitchingWhenReady(callback, timeout)`.
    fn get_preferred_account_for_switching_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
        timeout: TimeDelta,
    );
}

/// `base::SequencedTaskRunner::GetCurrentDefault()->PostTask`.
pub trait TaskPoster {
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// The histogram calls of `ProfileMetricsService`.
pub trait ProfileMetrics {
    fn uma_histogram_enumeration(&self, name: &str, sample: i32);
    fn uma_histogram_exact_linear(&self, name: &str, sample: i32, exclusive_max: i32);
}

/// The collaborators of the recorder.
pub struct Dependencies {
    pub pref_service: Rc<dyn AlignmentPrefs>,
    pub identity_manager: Rc<dyn IdentityView>,
    pub url_checks: Rc<dyn GoogleUrlChecks>,
    pub timer_factory: Rc<dyn PersistentTimerFactory>,
    pub profile_metrics: Rc<dyn ProfileMetrics>,
    pub task_poster: Rc<dyn TaskPoster>,
    pub clock: Rc<dyn Clock>,
}

/// `RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_time_pref(
        GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
        NULL_TIME,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_integer_pref(
        GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK,
        0,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY,
        NULL_TIME,
        NO_REGISTRATION_FLAGS,
    );
}

/// Result of classifying a URL for Google web account alignment metrics.
#[derive(Clone, Debug, PartialEq, Eq)]
enum GoogleWebUrlClassification {
    Ignored,
    UnparameterizedNonSearch,
    ExplicitAccount(GaiaId),
}

/// Rolling 28-day UTC active-day bitmask anchored at `last_active_day` (UTC
/// midnight), where bit 0 represents `last_active_day` and bit `k` represents
/// `last_active_day - k` days.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActiveDayWindow {
    bitmask: u32,
    last_active_day: Time,
}

/// Returns the updated window after recording activity at `now` (normalized to
/// UTC midnight), or `None` if no write is needed (already recorded today or
/// the system clock moved backwards).
fn advance_active_day_window(current: ActiveDayWindow, now: Time) -> Option<ActiveDayWindow> {
    if now.is_null() {
        return None;
    }
    let today = utc_midnight(now);
    if current.last_active_day.is_null() {
        return Some(ActiveDayWindow {
            bitmask: 1,
            last_active_day: today,
        });
    }

    let last_day = utc_midnight(current.last_active_day);
    if today < last_day {
        // System clock moved backwards; leave stored history untouched.
        return None;
    }

    let masked_bitmask = current.bitmask & MASK_28_DAYS;
    if today == last_day {
        if masked_bitmask & 1 != 0 {
            return None;
        }
        return Some(ActiveDayWindow {
            bitmask: (masked_bitmask | 1) & MASK_28_DAYS,
            last_active_day: today,
        });
    }

    let delta_days = (today - last_day).in_days();
    if delta_days >= i64::from(ROLLING_WINDOW_DAYS) {
        return Some(ActiveDayWindow {
            bitmask: 1,
            last_active_day: today,
        });
    }

    // `delta_days` is in 1..28 here, so the shift is well defined.
    let shift = u32::try_from(delta_days).unwrap_or(0);
    let updated_bitmask = ((masked_bitmask << shift) | 1) & MASK_28_DAYS;
    Some(ActiveDayWindow {
        bitmask: updated_bitmask,
        last_active_day: today,
    })
}

/// Counts the active days in `[today - 27 days, today]`, where `today` is `now`
/// normalized to UTC midnight.
fn count_active_days_in_window(window: ActiveDayWindow, now: Time) -> i32 {
    if window.last_active_day.is_null() || now.is_null() {
        return 0;
    }

    let masked_bitmask = window.bitmask & MASK_28_DAYS;
    let today = utc_midnight(now);
    let last_day = utc_midnight(window.last_active_day);
    if today <= last_day {
        // Preserve stored history on same-day reads or backwards clock skew.
        return masked_bitmask.count_ones() as i32;
    }

    let delta_days = (today - last_day).in_days();
    if delta_days >= i64::from(ROLLING_WINDOW_DAYS) {
        return 0;
    }

    let shift = u32::try_from(delta_days).unwrap_or(0);
    ((masked_bitmask << shift) & MASK_28_DAYS).count_ones() as i32
}

fn is_all_ascii_digits(value: &[u8]) -> bool {
    !value.is_empty() && value.iter().all(|b| b.is_ascii_digit())
}

/// `base::StringToSizeT` on a string of digits. Fails on overflow.
fn parse_size_t(value: &[u8]) -> Option<usize> {
    if !is_all_ascii_digits(value) {
        return None;
    }
    std::str::from_utf8(value).ok()?.parse::<usize>().ok()
}

fn resolve_account_index_segment(
    index_segment: &[u8],
    identity_manager: &dyn IdentityView,
) -> GoogleWebUrlClassification {
    let Some(index) = parse_size_t(index_segment) else {
        return GoogleWebUrlClassification::Ignored;
    };
    // Use all accounts to preserve multi-login `/u/<index>` and `authuser=<N>`
    // slot numbering in the cookie-jar account list (which includes signed-out
    // entries), then filter out signed-out entries when resolving a match.
    let accounts = identity_manager.cached_cookie_jar_accounts();
    match accounts.get(index) {
        Some(account) if !account.signed_out && !account.gaia_id.empty() => {
            GoogleWebUrlClassification::ExplicitAccount(account.gaia_id.clone())
        }
        _ => GoogleWebUrlClassification::Ignored,
    }
}

fn resolve_authuser_selector(
    authuser_value: &[u8],
    identity_manager: &dyn IdentityView,
) -> GoogleWebUrlClassification {
    if authuser_value.is_empty() {
        return GoogleWebUrlClassification::Ignored;
    }
    if is_all_ascii_digits(authuser_value) {
        return resolve_account_index_segment(authuser_value, identity_manager);
    }
    // Require `@` before calling `gaia::AreEmailsSame()` because
    // `gaia::SanitizeEmail()` appends `@gmail.com` to bare strings without `@`.
    // Also bound length before scanning the cookie jar with `AreEmailsSame()`.
    // A value that is not UTF-8 cannot equal the UTF-8 email of any account.
    let Ok(authuser) = std::str::from_utf8(authuser_value) else {
        return GoogleWebUrlClassification::Ignored;
    };
    if authuser_value.len() > MAX_AUTHUSER_EMAIL_LENGTH || !authuser.contains('@') {
        return GoogleWebUrlClassification::Ignored;
    }
    for account in identity_manager.cached_cookie_jar_accounts() {
        if !account.signed_out
            && !account.email.is_empty()
            && !account.gaia_id.empty()
            && are_emails_same(authuser, &account.email)
        {
            return GoogleWebUrlClassification::ExplicitAccount(account.gaia_id);
        }
    }
    GoogleWebUrlClassification::Ignored
}

fn find_subslice(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|i| from + i)
}

/// Extracts the `<digits>` segment from the first anchored `/u/<digits>` path
/// segment (followed by `/` or end of path), if present.
fn extract_path_account_index_segment(path: &[u8]) -> Option<&[u8]> {
    const PREFIX: &[u8] = b"/u/";
    let mut pos = 0;
    while let Some(found) = find_subslice(path, PREFIX, pos) {
        let segment_start = found + PREFIX.len();
        let segment_end = path[segment_start..]
            .iter()
            .position(|&b| b == b'/')
            .map_or(path.len(), |i| segment_start + i);
        let segment = &path[segment_start..segment_end];
        if is_all_ascii_digits(segment) {
            return Some(segment);
        }
        // Resume at the trailing `/` of `PREFIX` so overlapping paths like
        // `/u/u/0` still match the following `/u/0`.
        pos = found + PREFIX.len() - 1;
    }
    None
}

/// Classifies `url` for Google web account alignment metrics, reading cached
/// cookie-jar accounts from `identity_manager` only when an explicit selector
/// needs resolution.
///
/// 1. Checks `authuser=` (non-negative index or case-insensitive email match),
///    taking precedence over `/u/<index>`.
/// 2. Checks `/u/<index>` path segments (non-negative index).
///    Unresolved, signed-out, or out-of-range explicit selectors return
///    `Ignored` without falling back to index 0 or `UnparameterizedNonSearch`.
/// 3. Returns `UnparameterizedNonSearch` when no explicit selector is present,
///    excluding Google Search and Google Homepage URLs (which return `Ignored`).
fn classify_google_web_url(
    url: &GURL,
    identity_manager: &dyn IdentityView,
    url_checks: &dyn GoogleUrlChecks,
) -> GoogleWebUrlClassification {
    // Fast-reject non-Google and non-HTTPS URLs before the domain checks.
    if !url.is_valid() || !url.scheme_is(b"https") || !contains_subslice(url.host(), b"google") {
        return GoogleWebUrlClassification::Ignored;
    }

    if !url_checks.is_google_domain_url(url) || url_checks.has_gaia_host(url) {
        return GoogleWebUrlClassification::Ignored;
    }

    // `authuser=` takes precedence over `/u/<index>`.
    if let Some(authuser_value) = get_value_for_key_in_query(url, "authuser") {
        return resolve_authuser_selector(&authuser_value, identity_manager);
    }

    if let Some(path_index) = extract_path_account_index_segment(url.path()) {
        return resolve_account_index_segment(path_index, identity_manager);
    }

    if url_checks.is_google_search_url(url) || url_checks.is_google_home_page_url(url) {
        return GoogleWebUrlClassification::Ignored;
    }

    GoogleWebUrlClassification::UnparameterizedNonSearch
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    find_subslice(haystack, needle, 0).is_some()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AlignmentSnapshot {
    most_active_account: Option<GoogleWebMostActiveAccount>,
    primary_active_days: i32,
    switching_candidate_active_days: Option<i32>,
    unparameterized_non_search_active_days: i32,
}

/// Tracks active UTC days per Google account on Google domain HTTPS URLs over a
/// rolling 28-day window to inform account switching decisions. Stores coarse
/// per-day bitmasks locally per account, and profile prefs (for unparameterized
/// non-Search signal coverage), and emits daily aggregate UMA histograms.
pub struct GoogleWebAccountAlignmentRecorder {
    weak_self: Weak<Self>,
    deps: Dependencies,
    account_preview_data_service: RefCell<Option<Rc<dyn AccountPreviewSource>>>,
    before_emit_callback: Option<Box<dyn Fn()>>,
    identity_observed: Cell<bool>,
    // Advanced by `stop_daily_metrics_timer`, like `InvalidateWeakPtrs()`.
    weak_generation: Cell<u64>,
    daily_metrics_timer: RefCell<Option<Box<dyn Any>>>,
}

impl GoogleWebAccountAlignmentRecorder {
    /// `account_preview_data_service` may be `None` when the preview service is
    /// unavailable. `before_emit_callback` is invoked right before daily metrics
    /// are emitted (when a primary account is signed in).
    ///
    /// The recorder observes the identity manager, which the embedder reports
    /// through the `on_*` methods. It starts the daily timer if it can.
    pub fn new(
        deps: Dependencies,
        account_preview_data_service: Option<Rc<dyn AccountPreviewSource>>,
        before_emit_callback: Option<Box<dyn Fn()>>,
    ) -> Rc<Self> {
        let recorder = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            deps,
            account_preview_data_service: RefCell::new(account_preview_data_service),
            before_emit_callback,
            identity_observed: Cell::new(true),
            weak_generation: Cell::new(0),
            daily_metrics_timer: RefCell::new(None),
        });
        recorder.maybe_start_daily_metrics_timer();
        recorder
    }

    /// `RecordUrlInteraction(url)`.
    pub fn record_url_interaction(&self, url: &GURL) {
        if !self.deps.identity_manager.has_primary_account() {
            return;
        }

        let classification = classify_google_web_url(
            url,
            self.deps.identity_manager.as_ref(),
            self.deps.url_checks.as_ref(),
        );
        match classification {
            GoogleWebUrlClassification::Ignored => {}
            GoogleWebUrlClassification::ExplicitAccount(gaia_id) => {
                self.record_account_active_day(&gaia_id, self.deps.clock.now());
            }
            GoogleWebUrlClassification::UnparameterizedNonSearch => {
                self.record_unparameterized_active_day(self.deps.clock.now());
            }
        }
    }

    /// `GetActiveDaysLast28Days(gaia_id)`.
    pub fn get_active_days_last_28_days(&self, gaia_id: &GaiaId) -> i32 {
        self.active_days_last_28_days(gaia_id, self.deps.clock.now())
    }

    /// `GetUnparameterizedNonSearchActiveDaysLast28Days()`.
    pub fn get_unparameterized_non_search_active_days_last_28_days(&self) -> i32 {
        self.unparameterized_non_search_active_days_last_28_days(self.deps.clock.now())
    }

    /// `Shutdown()`.
    pub fn shutdown(&self) {
        self.identity_observed.set(false);
        *self.account_preview_data_service.borrow_mut() = None;
        self.stop_daily_metrics_timer();
    }

    /// `IdentityManager::Observer::OnPrimaryAccountChanged`, for the kSignin
    /// consent level.
    pub fn on_primary_account_changed(&self, change: PrimaryAccountChangeType) {
        if !self.identity_observed.get() {
            return;
        }
        match change {
            PrimaryAccountChangeType::None => {}
            PrimaryAccountChangeType::Set => {
                self.invalidate_weak_ptrs();
                self.maybe_start_daily_metrics_timer();
            }
            PrimaryAccountChangeType::Cleared => {
                self.stop_daily_metrics_timer();
                self.deps
                    .pref_service
                    .clear_pref(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME);
                self.deps
                    .pref_service
                    .clear_pref(GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK);
                self.deps
                    .pref_service
                    .clear_pref(GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY);
            }
        }
    }

    /// `IdentityManager::Observer::OnRefreshTokensLoaded`.
    pub fn on_refresh_tokens_loaded(&self) {
        if !self.identity_observed.get() {
            return;
        }
        self.maybe_start_daily_metrics_timer();
    }

    /// `IdentityManager::Observer::OnIdentityManagerShutdown`.
    pub fn on_identity_manager_shutdown(&self) {
        if !self.identity_observed.get() {
            return;
        }
        self.shutdown();
    }

    fn invalidate_weak_ptrs(&self) {
        self.weak_generation
            .set(self.weak_generation.get().wrapping_add(1));
    }

    fn maybe_start_daily_metrics_timer(&self) {
        if self.daily_metrics_timer.borrow().is_some()
            || !self.deps.identity_manager.refresh_tokens_loaded()
            || !self.deps.identity_manager.has_primary_account()
        {
            return;
        }
        // On first run (no previous emission timestamp), seed the pref to now so
        // the first emission waits 24 hours instead of firing synchronously.
        if self
            .deps
            .pref_service
            .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
            .is_null()
        {
            self.deps.pref_service.set_time(
                GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
                self.deps.clock.now(),
            );
        }
        let weak = self.weak_self.clone();
        let task: Box<dyn Fn()> = Box::new(move || {
            if let Some(recorder) = weak.upgrade() {
                recorder.emit_daily_metrics();
            }
        });
        let handle = self.deps.timer_factory.start(
            GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
            DAILY_METRICS_INTERVAL,
            task,
        );
        *self.daily_metrics_timer.borrow_mut() = Some(handle);
    }

    fn stop_daily_metrics_timer(&self) {
        // Take the timer out and end the borrow before it is dropped.
        let timer = self.daily_metrics_timer.borrow_mut().take();
        drop(timer);
        self.invalidate_weak_ptrs();
    }

    fn active_days_last_28_days(&self, gaia_id: &GaiaId, now: Time) -> i32 {
        if gaia_id.empty() {
            return 0;
        }

        let Some(last_active_day) = self.deps.pref_service.google_web_last_active_day(gaia_id)
        else {
            return 0;
        };

        let window = ActiveDayWindow {
            bitmask: (self
                .deps
                .pref_service
                .google_web_active_days_bitmask(gaia_id) as u32)
                & MASK_28_DAYS,
            last_active_day,
        };
        count_active_days_in_window(window, now)
    }

    fn unparameterized_non_search_active_days_last_28_days(&self, now: Time) -> i32 {
        let window = self.unparameterized_window();
        count_active_days_in_window(window, now)
    }

    fn unparameterized_window(&self) -> ActiveDayWindow {
        ActiveDayWindow {
            bitmask: (self
                .deps
                .pref_service
                .get_integer(GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK)
                as u32)
                & MASK_28_DAYS,
            last_active_day: self
                .deps
                .pref_service
                .get_time(GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY),
        }
    }

    fn record_account_active_day(&self, gaia_id: &GaiaId, now: Time) {
        let current = ActiveDayWindow {
            bitmask: (self
                .deps
                .pref_service
                .google_web_active_days_bitmask(gaia_id) as u32)
                & MASK_28_DAYS,
            last_active_day: self
                .deps
                .pref_service
                .google_web_last_active_day(gaia_id)
                .unwrap_or(NULL_TIME),
        };

        let Some(updated) = advance_active_day_window(current, now) else {
            return;
        };

        self.deps.pref_service.set_google_web_active_days(
            gaia_id,
            updated.bitmask as i32,
            updated.last_active_day,
        );
    }

    fn record_unparameterized_active_day(&self, now: Time) {
        let current = self.unparameterized_window();
        let Some(updated) = advance_active_day_window(current, now) else {
            return;
        };

        self.deps.pref_service.set_integer(
            GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK,
            updated.bitmask as i32,
        );
        self.deps.pref_service.set_time(
            GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY,
            updated.last_active_day,
        );
    }

    /// Callback that runs `on_switching_candidate_ready_for_emission` while the
    /// recorder is alive and no `stop_daily_metrics_timer` happened since.
    fn emit_callback(&self) -> Box<dyn FnOnce(Option<AccountPreviewPreference>)> {
        let weak = self.weak_self.clone();
        let generation = self.weak_generation.get();
        Box::new(move |candidate| {
            if let Some(recorder) = weak.upgrade() {
                if recorder.weak_generation.get() == generation {
                    recorder.on_switching_candidate_ready_for_emission(candidate);
                }
            }
        })
    }

    fn build_alignment_snapshot(
        &self,
        now: Time,
        switching_candidate: Option<AccountPreviewPreference>,
    ) -> AlignmentSnapshot {
        assert!(
            self.deps.identity_manager.refresh_tokens_loaded(),
            "refresh tokens must be loaded"
        );
        let primary_gaia_id = self.deps.identity_manager.primary_gaia_id();
        assert!(
            !primary_gaia_id.empty(),
            "a primary account must be signed in"
        );

        let mut switching_candidate_gaia_id = GaiaId::default();
        if let Some(candidate) = switching_candidate {
            if !candidate.gaia_id.empty() && candidate.gaia_id != primary_gaia_id {
                switching_candidate_gaia_id = candidate.gaia_id;
            }
        }

        let primary_active_days = self.active_days_last_28_days(&primary_gaia_id, now);
        let switching_candidate_active_days = if switching_candidate_gaia_id.empty() {
            None
        } else {
            Some(self.active_days_last_28_days(&switching_candidate_gaia_id, now))
        };
        let unparameterized_non_search_active_days =
            self.unparameterized_non_search_active_days_last_28_days(now);

        // Scan refresh-token and cached valid signed-in cookie-jar accounts
        // directly, so that the emission works before the cookie jar refreshes.
        let mut max_other_active_days = 0;
        let mut update_max_other = |gaia_id: &GaiaId| {
            if gaia_id.empty()
                || *gaia_id == primary_gaia_id
                || *gaia_id == switching_candidate_gaia_id
            {
                return;
            }
            max_other_active_days =
                max_other_active_days.max(self.active_days_last_28_days(gaia_id, now));
        };
        for gaia_id in self.deps.identity_manager.accounts_with_refresh_tokens() {
            update_max_other(&gaia_id);
        }
        for account in self.deps.identity_manager.cached_valid_signed_in_accounts() {
            update_max_other(&account.gaia_id);
        }

        let switching_candidate_days = switching_candidate_active_days.unwrap_or(0);
        let max_active_days = primary_active_days
            .max(switching_candidate_days)
            .max(max_other_active_days);

        // Break ties deterministically in favor of Primary > SwitchingCandidate >
        // Other so ties default to Chrome's current primary account.
        let most_active_account = if max_active_days == 0 {
            GoogleWebMostActiveAccount::NoUsage
        } else if primary_active_days == max_active_days {
            GoogleWebMostActiveAccount::PrimaryAccount
        } else if switching_candidate_active_days.is_some()
            && switching_candidate_days == max_active_days
        {
            GoogleWebMostActiveAccount::SwitchingCandidate
        } else {
            GoogleWebMostActiveAccount::OtherAccount
        };

        AlignmentSnapshot {
            most_active_account: Some(most_active_account),
            primary_active_days,
            switching_candidate_active_days,
            unparameterized_non_search_active_days,
        }
    }

    fn emit_daily_metrics(&self) {
        if !self.deps.identity_manager.has_primary_account() {
            return;
        }

        let do_emit = self.emit_callback();

        let preview = self.account_preview_data_service.borrow().clone();
        if let Some(preview) = preview {
            // Wait for any in-flight preview batch refresh before recording the
            // daily histograms.
            preview.get_preferred_account_for_switching_when_ready(
                do_emit,
                SWITCHING_CANDIDATE_FETCH_TIMEOUT,
            );
            return;
        }

        // Post asynchronously, to match the preview service and to avoid invoking
        // `before_emit_callback` synchronously during construction or inside the
        // timer.
        self.deps
            .task_poster
            .post_task(Box::new(move || do_emit(None)));
    }

    fn on_switching_candidate_ready_for_emission(
        &self,
        switching_candidate: Option<AccountPreviewPreference>,
    ) {
        if !self.deps.identity_manager.has_primary_account() {
            return;
        }

        if let Some(callback) = &self.before_emit_callback {
            callback();
        }

        let snapshot = self.build_alignment_snapshot(self.deps.clock.now(), switching_candidate);
        let metrics = self.deps.profile_metrics.as_ref();
        let most_active = snapshot
            .most_active_account
            .map_or(0, |account| account as i32);

        metrics.uma_histogram_enumeration(
            "Signin.GoogleWebAccountAlignment.MostActiveAccount.Last28Days",
            most_active,
        );
        metrics.uma_histogram_exact_linear(
            "Signin.GoogleWebAccountAlignment.ActiveDays.PrimaryAccount.Last28Days",
            snapshot.primary_active_days,
            ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX,
        );
        metrics.uma_histogram_exact_linear(
            "Signin.GoogleWebAccountAlignment.ActiveDays.UnparameterizedNonSearch.Last28Days",
            snapshot.unparameterized_non_search_active_days,
            ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX,
        );

        if let Some(switching_candidate_days) = snapshot.switching_candidate_active_days {
            metrics.uma_histogram_enumeration(
                "Signin.GoogleWebAccountAlignment.MostActiveAccount.WithSwitchingCandidate.Last28Days",
                most_active,
            );
            metrics.uma_histogram_exact_linear(
                "Signin.GoogleWebAccountAlignment.ActiveDays.PrimaryAccount.WithSwitchingCandidate.Last28Days",
                snapshot.primary_active_days,
                ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX,
            );
            metrics.uma_histogram_exact_linear(
                "Signin.GoogleWebAccountAlignment.ActiveDays.SwitchingCandidate.Last28Days",
                switching_candidate_days,
                ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX,
            );
            metrics.uma_histogram_exact_linear(
                "Signin.GoogleWebAccountAlignment.ActiveDays.UnparameterizedNonSearch.WithSwitchingCandidate.Last28Days",
                snapshot.unparameterized_non_search_active_days,
                ACTIVE_DAYS_HISTOGRAM_EXCLUSIVE_MAX,
            );
        }
    }
}

#[cfg(test)]
mod tests;
