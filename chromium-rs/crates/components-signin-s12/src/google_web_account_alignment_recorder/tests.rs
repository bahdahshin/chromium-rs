// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the 25 `TEST_F` tests of
//! `components/signin/public/browser/google_web_account_alignment_recorder_unittest.cc`.
//!
//! The fixture is a set of fakes. `Scheduler` plays the part of
//! `base::test::TaskEnvironment` with `MOCK_TIME`: it runs posted tasks and
//! fires the persistent timers in time order when the test fast-forwards. The
//! fake timers follow `PersistentRepeatingTimer::Start()` and `OnTimerFired()`.
//! `FakePreview` posts its answers like `TestAccountPreviewDataService`, and
//! its deferred requests are answered by `run_pending_switching_account_requests`.
//! Requests that are still pending never time out in this fake. No test in
//! this module fast-forwards past the 30 second timeout while one is pending.
//! `FakeMetrics` records each histogram twice, once under its own name and once
//! with the `.Profile1` suffix, as `ProfileMetricsService` does for context 1.
//! `FakeUrlChecks` stands in for `google_util` and `gaia` for the hosts that
//! these tests use.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use components_signin_s1::signin_pref_names::{
    GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
    GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK, GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY,
};
use google_apis_common_s1::time_util::utc_midnight;
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::*;

/// The start of every test: 02:00 UTC on a fixed day, as the C++ fixture
/// aligns to 02:00 UTC.
fn start_time() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(20) + TimeDelta::from_hours(2)
}

const MOST_ACTIVE: &str = "Signin.GoogleWebAccountAlignment.MostActiveAccount.Last28Days";
const MOST_ACTIVE_WITH_CANDIDATE: &str =
    "Signin.GoogleWebAccountAlignment.MostActiveAccount.WithSwitchingCandidate.Last28Days";
const PRIMARY_LAST28: &str =
    "Signin.GoogleWebAccountAlignment.ActiveDays.PrimaryAccount.Last28Days";
const PRIMARY_WITH_CANDIDATE: &str =
    "Signin.GoogleWebAccountAlignment.ActiveDays.PrimaryAccount.WithSwitchingCandidate.Last28Days";
const CANDIDATE_LAST28: &str =
    "Signin.GoogleWebAccountAlignment.ActiveDays.SwitchingCandidate.Last28Days";
const UNPARAM_LAST28: &str =
    "Signin.GoogleWebAccountAlignment.ActiveDays.UnparameterizedNonSearch.Last28Days";
const UNPARAM_WITH_CANDIDATE: &str =
    "Signin.GoogleWebAccountAlignment.ActiveDays.UnparameterizedNonSearch.WithSwitchingCandidate.Last28Days";

fn profile1(name: &str) -> String {
    format!("{name}.Profile1")
}

fn most(account: GoogleWebMostActiveAccount) -> i32 {
    account as i32
}

fn gaia(id: &str) -> GaiaId {
    GaiaId::new(id.to_string())
}

fn url(spec: &str) -> GURL {
    gurl(spec)
}

fn cookie(email: &str, gaia_id: GaiaId, signed_out: bool) -> CookieJarAccount {
    CookieJarAccount {
        email: email.to_string(),
        gaia_id,
        signed_out,
    }
}

fn signed_in(email: &str, gaia_id: GaiaId) -> CookieJarAccount {
    cookie(email, gaia_id, false)
}

fn null_time() -> Time {
    Time::from_origin(TimeDelta::ZERO)
}

/// The persistent timer of one `start()` call.
struct TimerState {
    clock: TestClock,
    prefs: Rc<FakePrefs>,
    pref_path: String,
    interval: TimeDelta,
    task: Box<dyn Fn()>,
    active: Cell<bool>,
    due: Cell<Option<Time>>,
}

impl TimerState {
    /// `PersistentRepeatingTimer::Start()`.
    fn start(&self) {
        if !self.active.get() || self.due.get().is_some() {
            return;
        }
        let desired = self.prefs.get_time(&self.pref_path) + self.interval;
        if desired <= self.clock.now() {
            self.fire();
        } else {
            self.due.set(Some(desired));
        }
    }

    /// `PersistentRepeatingTimer::OnTimerFired()`.
    fn fire(&self) {
        self.due.set(None);
        self.prefs.set_time(&self.pref_path, self.clock.now());
        (self.task)();
        self.start();
    }
}

/// The handle that `start()` returns. Dropping it stops the timer.
struct TimerHandle(Rc<TimerState>);

impl Drop for TimerHandle {
    fn drop(&mut self) {
        self.0.active.set(false);
        self.0.due.set(None);
    }
}

/// The mock task environment: posted tasks and the timers, in mock time.
struct Scheduler {
    clock: TestClock,
    prefs: Rc<FakePrefs>,
    posted: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    timers: RefCell<Vec<Rc<TimerState>>>,
}

impl Scheduler {
    fn new(clock: TestClock, prefs: Rc<FakePrefs>) -> Self {
        Self {
            clock,
            prefs,
            posted: RefCell::new(VecDeque::new()),
            timers: RefCell::new(Vec::new()),
        }
    }

    /// `TaskEnvironment::FastForwardBy()`: runs the posted tasks and the timers
    /// that are due up to `now + delta`, in time order, then ends at that time.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let target = self.clock.now() + delta;
        loop {
            let posted = self.posted.borrow_mut().pop_front();
            if let Some(task) = posted {
                task();
                continue;
            }
            let next = {
                let mut timers = self.timers.borrow_mut();
                timers.retain(|timer| timer.active.get());
                timers
                    .iter()
                    .filter_map(|timer| timer.due.get().map(|due| (due, timer.clone())))
                    .filter(|(due, _)| *due <= target)
                    .min_by_key(|(due, _)| *due)
            };
            match next {
                Some((due, timer)) => {
                    self.clock.set_now(due);
                    timer.fire();
                }
                None => break,
            }
        }
        self.clock.set_now(target);
    }

    /// Runs the posted tasks that are ready now, without moving the clock.
    fn run_posted_tasks(&self) {
        loop {
            let posted = self.posted.borrow_mut().pop_front();
            match posted {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

impl PersistentTimerFactory for Scheduler {
    fn start(&self, pref_path: &str, interval: TimeDelta, task: Box<dyn Fn()>) -> Box<dyn Any> {
        let timer = Rc::new(TimerState {
            clock: self.clock.clone(),
            prefs: self.prefs.clone(),
            pref_path: pref_path.to_string(),
            interval,
            task,
            active: Cell::new(true),
            due: Cell::new(None),
        });
        self.timers.borrow_mut().push(timer.clone());
        timer.start();
        Box::new(TimerHandle(timer))
    }
}

impl TaskPoster for Scheduler {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.posted.borrow_mut().push_back(task);
    }
}

#[derive(Default)]
struct FakePrefs {
    integers: RefCell<HashMap<String, i32>>,
    times: RefCell<HashMap<String, Time>>,
    accounts: RefCell<HashMap<GaiaId, (i32, Time)>>,
    signin_writes: Cell<usize>,
    unparameterized_bitmask_writes: Cell<usize>,
}

impl FakePrefs {
    fn has_account_prefs(&self, gaia_id: &GaiaId) -> bool {
        self.accounts.borrow().contains_key(gaia_id)
    }

    /// `SigninPrefs::RemoveAllAccountPrefsExcept({})`.
    fn remove_all_account_prefs(&self) {
        self.accounts.borrow_mut().clear();
    }

    fn signin_writes(&self) -> usize {
        self.signin_writes.get()
    }

    fn unparameterized_bitmask_writes(&self) -> usize {
        self.unparameterized_bitmask_writes.get()
    }
}

impl AlignmentPrefs for FakePrefs {
    fn get_integer(&self, path: &str) -> i32 {
        self.integers.borrow().get(path).copied().unwrap_or(0)
    }

    fn set_integer(&self, path: &str, value: i32) {
        if path == GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK {
            self.unparameterized_bitmask_writes
                .set(self.unparameterized_bitmask_writes.get() + 1);
        }
        self.integers.borrow_mut().insert(path.to_string(), value);
    }

    fn get_time(&self, path: &str) -> Time {
        self.times
            .borrow()
            .get(path)
            .copied()
            .unwrap_or_else(null_time)
    }

    fn set_time(&self, path: &str, value: Time) {
        self.times.borrow_mut().insert(path.to_string(), value);
    }

    fn clear_pref(&self, path: &str) {
        self.integers.borrow_mut().remove(path);
        self.times.borrow_mut().remove(path);
    }

    fn google_web_active_days_bitmask(&self, gaia_id: &GaiaId) -> i32 {
        self.accounts
            .borrow()
            .get(gaia_id)
            .map_or(0, |entry| entry.0)
    }

    fn google_web_last_active_day(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accounts.borrow().get(gaia_id).map(|entry| entry.1)
    }

    fn set_google_web_active_days(&self, gaia_id: &GaiaId, bitmask: i32, last_active_day: Time) {
        self.signin_writes.set(self.signin_writes.get() + 1);
        self.accounts
            .borrow_mut()
            .insert(gaia_id.clone(), (bitmask, last_active_day));
    }
}

/// The identity manager. The refresh tokens are loaded unless a test resets
/// them, as in `IdentityTestEnvironment`.
struct FakeIdentity {
    primary: RefCell<Option<GaiaId>>,
    tokens_loaded: Cell<bool>,
    token_accounts: RefCell<Vec<GaiaId>>,
    accounts_on_disk: RefCell<Vec<GaiaId>>,
    cookie_jar: RefCell<Vec<CookieJarAccount>>,
}

impl FakeIdentity {
    fn new() -> Self {
        Self {
            primary: RefCell::new(None),
            tokens_loaded: Cell::new(true),
            token_accounts: RefCell::new(Vec::new()),
            accounts_on_disk: RefCell::new(Vec::new()),
            cookie_jar: RefCell::new(Vec::new()),
        }
    }

    /// `MakeAccountAvailable()`. The primary account is also set when `primary`.
    fn make_account_available(&self, gaia_id: GaiaId, primary: bool) {
        if !self.token_accounts.borrow().contains(&gaia_id) {
            self.token_accounts.borrow_mut().push(gaia_id.clone());
        }
        if primary {
            *self.primary.borrow_mut() = Some(gaia_id);
        }
    }

    fn clear_primary_account(&self) {
        *self.primary.borrow_mut() = None;
    }

    fn set_cookie_accounts(&self, accounts: Vec<CookieJarAccount>) {
        *self.cookie_jar.borrow_mut() = accounts;
    }

    /// `ResetToAccountsNotYetLoadedFromDiskState()`.
    fn reset_to_accounts_not_yet_loaded(&self) {
        *self.accounts_on_disk.borrow_mut() = self.token_accounts.borrow().clone();
        self.token_accounts.borrow_mut().clear();
        self.tokens_loaded.set(false);
    }

    /// `ReloadAccountsFromDisk()`.
    fn reload_accounts_from_disk(&self) {
        *self.token_accounts.borrow_mut() = self.accounts_on_disk.borrow().clone();
    }

    /// `WaitForRefreshTokensLoaded()`.
    fn wait_for_refresh_tokens_loaded(&self) {
        self.tokens_loaded.set(true);
    }
}

impl IdentityView for FakeIdentity {
    fn has_primary_account(&self) -> bool {
        self.primary.borrow().is_some()
    }

    fn primary_gaia_id(&self) -> GaiaId {
        self.primary.borrow().clone().unwrap_or_default()
    }

    fn refresh_tokens_loaded(&self) -> bool {
        self.tokens_loaded.get()
    }

    fn accounts_with_refresh_tokens(&self) -> Vec<GaiaId> {
        self.token_accounts.borrow().clone()
    }

    fn cached_cookie_jar_accounts(&self) -> Vec<CookieJarAccount> {
        self.cookie_jar.borrow().clone()
    }

    fn cached_valid_signed_in_accounts(&self) -> Vec<CookieJarAccount> {
        self.cookie_jar
            .borrow()
            .iter()
            .filter(|account| !account.signed_out)
            .cloned()
            .collect()
    }
}

/// The preview service. Without a deferral it answers with the stored
/// preference, after a posted task, like `TestAccountPreviewDataService`.
/// A pending preview request, answered with the preference it gets.
type PendingPreviewAnswer = Box<dyn FnOnce(Option<AccountPreviewPreference>)>;

struct FakePreview {
    scheduler: Rc<Scheduler>,
    preferred: RefCell<Option<AccountPreviewPreference>>,
    defer: Cell<bool>,
    pending: RefCell<Vec<PendingPreviewAnswer>>,
    last_timeout: Cell<Option<TimeDelta>>,
}

impl FakePreview {
    fn new(scheduler: Rc<Scheduler>) -> Self {
        Self {
            scheduler,
            preferred: RefCell::new(None),
            defer: Cell::new(false),
            pending: RefCell::new(Vec::new()),
            last_timeout: Cell::new(None),
        }
    }

    /// `SetPreferredAccountForSwitching()`.
    fn set_preferred_account_for_switching(&self, preference: Option<AccountPreviewPreference>) {
        *self.preferred.borrow_mut() = preference;
    }

    fn set_defer_switching_account_requests(&self, defer: bool) {
        self.defer.set(defer);
    }

    fn has_pending_switching_account_requests(&self) -> bool {
        !self.pending.borrow().is_empty()
    }

    fn last_switching_account_request_timeout(&self) -> Option<TimeDelta> {
        self.last_timeout.get()
    }

    /// `RunPendingSwitchingAccountRequests()`: answers the deferred requests now.
    fn run_pending_switching_account_requests(&self, preference: Option<AccountPreviewPreference>) {
        *self.preferred.borrow_mut() = preference.clone();
        let requests = std::mem::take(&mut *self.pending.borrow_mut());
        for callback in requests {
            callback(preference.clone());
        }
    }
}

impl AccountPreviewSource for FakePreview {
    fn get_preferred_account_for_switching_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
        timeout: TimeDelta,
    ) {
        self.last_timeout.set(Some(timeout));
        if !self.defer.get() {
            let preferred = self.preferred.borrow().clone();
            self.scheduler
                .post_task(Box::new(move || callback(preferred)));
            return;
        }
        self.pending.borrow_mut().push(callback);
    }
}

/// The profile metrics. Each call is recorded under its name and under the
/// `.Profile1` name, as `ProfileMetricsService` with context 1 does.
#[derive(Default)]
struct FakeMetrics {
    records: RefCell<Vec<(String, i32)>>,
}

impl FakeMetrics {
    fn record(&self, name: &str, sample: i32) {
        let mut records = self.records.borrow_mut();
        records.push((name.to_string(), sample));
        records.push((profile1(name), sample));
    }
}

impl ProfileMetrics for FakeMetrics {
    fn uma_histogram_enumeration(&self, name: &str, sample: i32) {
        self.record(name, sample);
    }

    fn uma_histogram_exact_linear(&self, name: &str, sample: i32, _exclusive_max: i32) {
        self.record(name, sample);
    }
}

/// The histogram tester. It sees the samples that were recorded after it was
/// created.
struct HistogramTester {
    metrics: Rc<FakeMetrics>,
    start: usize,
}

impl HistogramTester {
    fn new(metrics: &Rc<FakeMetrics>) -> Self {
        Self {
            metrics: metrics.clone(),
            start: metrics.records.borrow().len(),
        }
    }

    fn samples(&self, name: &str) -> Vec<i32> {
        self.metrics.records.borrow()[self.start..]
            .iter()
            .filter(|(recorded, _)| recorded == name)
            .map(|(_, sample)| *sample)
            .collect()
    }

    fn expect_unique_sample(&self, name: &str, value: i32) {
        assert_eq!(self.samples(name), vec![value], "histogram {name}");
    }

    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(self.samples(name).len(), count, "histogram {name}");
    }
}

/// The Google URL checks for the hosts of these tests.
struct FakeUrlChecks;

fn host_text(url: &GURL) -> &str {
    std::str::from_utf8(url.host()).unwrap_or("")
}

fn is_google_host(host: &str) -> bool {
    host == "google.com" || host.ends_with(".google.com")
}

impl GoogleUrlChecks for FakeUrlChecks {
    fn is_google_domain_url(&self, url: &GURL) -> bool {
        let port = url.port();
        let standard_port = port.is_empty() || port == b"443";
        is_google_host(host_text(url)) && standard_port
    }

    fn has_gaia_host(&self, url: &GURL) -> bool {
        host_text(url) == "accounts.google.com"
    }

    fn is_google_search_url(&self, url: &GURL) -> bool {
        self.is_google_domain_url(url) && url.path().starts_with(b"/search")
    }

    fn is_google_home_page_url(&self, url: &GURL) -> bool {
        let host = host_text(url);
        (host == "www.google.com" || host == "google.com")
            && url.path() == b"/"
            && !url.has_query()
            && self.is_google_domain_url(url)
    }
}

/// The collaborators of one test, and the handles that the test uses.
struct Env {
    clock: TestClock,
    scheduler: Rc<Scheduler>,
    prefs: Rc<FakePrefs>,
    identity: Rc<FakeIdentity>,
    preview: Rc<FakePreview>,
    metrics: Rc<FakeMetrics>,
}

impl Env {
    fn new() -> Self {
        let clock = TestClock::default();
        clock.set_now(start_time());
        let prefs = Rc::new(FakePrefs::default());
        let scheduler = Rc::new(Scheduler::new(clock.clone(), prefs.clone()));
        let preview = Rc::new(FakePreview::new(scheduler.clone()));
        Self {
            clock,
            scheduler,
            prefs,
            identity: Rc::new(FakeIdentity::new()),
            preview,
            metrics: Rc::new(FakeMetrics::default()),
        }
    }

    /// Builds the recorder. `with_preview` is false for the `nullptr` preview
    /// service of the C++ tests.
    fn recorder(
        &self,
        with_preview: bool,
        before_emit: Option<Box<dyn Fn()>>,
    ) -> Rc<GoogleWebAccountAlignmentRecorder> {
        let deps = Dependencies {
            pref_service: self.prefs.clone(),
            identity_manager: self.identity.clone(),
            url_checks: Rc::new(FakeUrlChecks),
            timer_factory: self.scheduler.clone(),
            profile_metrics: self.metrics.clone(),
            task_poster: self.scheduler.clone(),
            clock: Rc::new(self.clock.clone()),
        };
        let preview: Option<Rc<dyn AccountPreviewSource>> = if with_preview {
            Some(self.preview.clone())
        } else {
            None
        };
        GoogleWebAccountAlignmentRecorder::new(deps, preview, before_emit)
    }

    fn histograms(&self) -> HistogramTester {
        HistogramTester::new(&self.metrics)
    }

    /// `SignInPrimaryAccount()`. The recorder must be told with
    /// `on_primary_account_changed(Set)`, as the identity manager would do.
    fn sign_in_primary(&self, gaia_id: GaiaId) -> GaiaId {
        self.identity.make_account_available(gaia_id.clone(), true);
        gaia_id
    }

    fn set_cookie_accounts(&self, accounts: Vec<CookieJarAccount>) {
        self.identity.set_cookie_accounts(accounts);
    }

    /// `task_environment_.AdvanceClock()`: moves the clock and runs nothing.
    fn advance_clock(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }

    /// `task_environment_.FastForwardBy()`.
    fn fast_forward_by(&self, delta: TimeDelta) {
        self.scheduler.fast_forward_by(delta);
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    /// The `base::Time::Now().UTCMidnight()` of the C++ tests.
    fn today(&self) -> Time {
        utc_midnight(self.now())
    }
}

#[test]
fn resolves_authuser_numeric_and_email_case_insensitively() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    recorder.record_url_interaction(&url("https://mail.google.com/mail/?authuser=0"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);

    recorder.record_url_interaction(&url("https://drive.google.com/drive/?authuser=1"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 1);

    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url(
        "https://mail.google.com/mail/?authuser=WORK@EXAMPLE.COM",
    ));
    recorder.record_url_interaction(&url(
        "https://mail.google.com/mail/?authuser=Personal%40gmail.com",
    ));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 2);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );
}

#[test]
fn ignores_signed_out_cookie_jar_accounts_while_preserving_slot_indices() {
    let env = Env::new();
    let gaia_signed_out = gaia("gaia_signed_out");
    let gaia_signed_in = gaia("gaia_signed_in");
    env.sign_in_primary(gaia_signed_in.clone());
    env.set_cookie_accounts(vec![
        cookie("signedout@gmail.com", gaia_signed_out.clone(), true),
        signed_in("work@example.com", gaia_signed_in.clone()),
    ]);

    let recorder = env.recorder(true, None);

    // Slot 0 is signed out in the cookie jar and must not be credited via index,
    // path, or email selector.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/?authuser=0"));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url(
        "https://mail.google.com/mail/?authuser=signedout@gmail.com",
    ));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_signed_out), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_signed_in), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );

    // Slot 1 remains index 1 even though slot 0 is signed out.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_signed_in), 1);

    // Even if the signed-out cookie-jar account still has unpruned prefs with
    // more active days, daily emission skips signed-out cookie-jar entries.
    env.prefs
        .set_google_web_active_days(&gaia_signed_out, 0b11111, env.today());
    let histograms = env.histograms();
    env.fast_forward_by(TimeDelta::from_days(1));
    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
}

#[test]
fn authuser_takes_precedence_over_path_segment() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    // Unresolved `authuser=9` takes precedence over `/u/0/` and is ignored.
    recorder.record_url_interaction(&url("https://docs.google.com/document/u/0/edit?authuser=9"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );

    // `authuser=0` takes precedence over `/u/1/`.
    recorder.record_url_interaction(&url("https://docs.google.com/document/u/1/edit?authuser=0"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);

    // `authuser=work@example.com` takes precedence over `/u/0/`.
    recorder.record_url_interaction(&url(
        "https://docs.google.com/document/u/0/edit?authuser=work@example.com",
    ));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 1);
}

#[test]
fn resolves_path_segment_only_for_anchored_numeric_indices() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    // `/user/1/` and `/u/abc/` are not valid `/u/<index>` selectors, so
    // non-Search Google URLs with these paths count as unparameterized.
    recorder.record_url_interaction(&url("https://docs.google.com/user/1/edit"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        1
    );

    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://docs.google.com/u/abc/edit"));
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        2
    );

    // Valid anchored `/u/<index>` paths resolve to their cookie-jar accounts.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 1);

    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://drive.google.com/drive/u/1"));
    recorder.record_url_interaction(&url("https://mail.google.com/u/0"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 2);

    // Overlapping and subsequent `/u/<index>` segments are still matched, while
    // trailing `/u/` without digits is treated as unparameterized.
    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://docs.google.com/u/u/0/edit"));
    recorder.record_url_interaction(&url("https://docs.google.com/docs/u/abc/u/1/edit"));
    recorder.record_url_interaction(&url("https://docs.google.com/u/"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 3);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        3
    );
}

#[test]
fn ignores_unresolved_or_out_of_range_selectors_without_fallback() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    for spec in [
        "https://mail.google.com/mail/?authuser=2",
        "https://mail.google.com/mail/?authuser=-1",
        "https://mail.google.com/mail/?authuser=",
        "https://mail.google.com/mail/?authuser=other@gmail.com",
        "https://mail.google.com/mail/?authuser=personal",
        "https://mail.google.com/mail/u/2/#inbox",
    ] {
        recorder.record_url_interaction(&url(spec));
    }

    // Oversized `authuser=` email values (> 254 bytes) are rejected cleanly.
    let oversized_email = format!("{}@example.com", "a".repeat(250));
    recorder.record_url_interaction(&url(&format!(
        "https://mail.google.com/mail/?authuser={oversized_email}"
    )));

    env.set_cookie_accounts(Vec::new());
    recorder.record_url_interaction(&url("https://mail.google.com/mail/?authuser=0"));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));

    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );
}

#[test]
fn ignores_accounts_host_non_google_domains_non_https_schemes_and_non_standard_ports() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    for spec in [
        "https://accounts.google.com/ServiceLogin?authuser=1",
        "https://accounts.google.com/o/oauth2/v2/auth",
        "https://www.youtube.com/watch?v=abc&authuser=0",
        "https://example.com/u/0?authuser=0",
        "http://mail.google.com/mail/u/0/",
        "http://mail.google.com/mail/?authuser=0",
        "chrome://settings/?authuser=0",
        "ftp://mail.google.com/mail/u/0/",
        "https://mail.google.com:8443/mail/u/0/",
        "",
    ] {
        recorder.record_url_interaction(&url(spec));
    }

    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );
}

#[test]
fn ignores_unparameterized_search_and_homepage_but_resolves_explicit_search() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    recorder.record_url_interaction(&url("https://www.google.com/search?q=foo"));
    recorder.record_url_interaction(&url("https://www.google.com/"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );

    recorder.record_url_interaction(&url("https://www.google.com/search?q=foo&authuser=1"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 1);
}

#[test]
fn accumulates_active_days_across_distinct_days_and_multi_day_gaps() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    let recorder = env.recorder(true, None);

    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);

    // Day 0: multiple interactions on the same UTC day count as 1 day.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);

    env.advance_clock(TimeDelta::from_hours(16));
    recorder.record_url_interaction(&url("https://drive.google.com/drive/u/0/"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);

    // Day 1: next UTC day increments to 2.
    env.advance_clock(TimeDelta::from_hours(8));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);

    // Day 5 (4-day gap): increments to 3.
    env.advance_clock(TimeDelta::from_days(4));
    recorder.record_url_interaction(&url("https://calendar.google.com/calendar/?authuser=0"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 3);

    // Day 10 (no new interaction): count remains 3 inside the 28-day window.
    env.advance_clock(TimeDelta::from_days(5));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 3);
}

#[test]
fn expires_active_days_outside_rolling_28_day_window() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    let recorder = env.recorder(true, None);

    // Day 0 and Day 10 active.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    env.advance_clock(TimeDelta::from_days(10));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);

    // Day 27: Day 0 is 27 days ago (bit 27, still inside 28-day window [0..27]).
    env.advance_clock(TimeDelta::from_days(17));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);

    // Day 28: Day 0 expires; only Day 10 remains.
    env.advance_clock(TimeDelta::from_days(1));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);

    // Recording on Day 28 leaves Day 10 and Day 28 active.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);

    // Day 38: Day 10 is 28 days ago (expired); only Day 28 remains.
    env.advance_clock(TimeDelta::from_days(10));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);

    // Day 56: Day 28 is 28 days ago (expired); window is now empty.
    env.advance_clock(TimeDelta::from_days(18));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
}

#[test]
fn debounces_pref_writes_to_once_per_utc_day() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    let recorder = env.recorder(true, None);

    // First interaction on Day 0 writes once for the account.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert!(env.prefs.signin_writes() > 0);
    let signin_writes_after_first_day = env.prefs.signin_writes();

    // Repeated interactions on the same UTC day do not write prefs again.
    env.advance_clock(TimeDelta::from_hours(3));
    recorder.record_url_interaction(&url("https://drive.google.com/drive/u/0/"));
    env.advance_clock(TimeDelta::from_hours(12));
    recorder.record_url_interaction(&url("https://calendar.google.com/calendar/?authuser=0"));
    assert_eq!(env.prefs.signin_writes(), signin_writes_after_first_day);

    // Same debouncing applies to unparameterized non-Search profile prefs.
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    assert!(env.prefs.unparameterized_bitmask_writes() > 0);
    let unparam_writes_after_first_day = env.prefs.unparameterized_bitmask_writes();

    recorder.record_url_interaction(&url("https://meet.google.com/xyz-abcd-efg"));
    assert_eq!(
        env.prefs.unparameterized_bitmask_writes(),
        unparam_writes_after_first_day
    );

    // Next UTC day writes again for both.
    env.advance_clock(TimeDelta::from_hours(9));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://gemini.google.com/app"));
    assert!(env.prefs.signin_writes() > signin_writes_after_first_day);
    assert!(env.prefs.unparameterized_bitmask_writes() > unparam_writes_after_first_day);
}

#[test]
fn handles_backwards_system_clock_skew_safely() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    // Seed persisted usage anchored one UTC day in the future (representing
    // Day 0 and Day 2 active while the system clock has skewed back to Day 1).
    let future_day = env.today() + TimeDelta::from_days(1);
    env.prefs
        .set_google_web_active_days(&gaia_0, 0b101, future_day);
    env.prefs
        .set_integer(GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK, 0b101);
    env.prefs
        .set_time(GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY, future_day);

    let recorder = env.recorder(true, None);

    // While the clock is behind `last_active_day`, writes must be safe no-ops and
    // reads must preserve stored history without corrupting the bitmask.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        2
    );

    // Reaching the anchored day still preserves the 2 active days.
    env.advance_clock(TimeDelta::from_days(1));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 2);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        2
    );

    // Subsequent forward progression past the anchored day resumes normally.
    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 3);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        3
    );
}

#[test]
fn records_per_account_and_unparameterized_non_search_independently() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    let gaia_1 = gaia("gaia_1");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_0.clone()),
        signed_in("work@example.com", gaia_1.clone()),
    ]);

    let recorder = env.recorder(true, None);

    // Day 0: explicit gaia_0 + unparameterized Docs.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));

    // Day 1: explicit gaia_1 + unparameterized Meet + ignored Search.
    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://drive.google.com/drive/u/1/"));
    recorder.record_url_interaction(&url("https://meet.google.com/xyz-abcd-efg"));
    recorder.record_url_interaction(&url("https://www.google.com/search?q=chrome"));

    // Day 2: unparameterized Gemini only.
    env.advance_clock(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://gemini.google.com/app"));

    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_1), 1);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        3
    );
}

#[test]
fn most_active_account_emits_no_usage_and_breaks_ties_deterministically() {
    let env = Env::new();
    let primary = env.sign_in_primary(gaia("gaia_primary"));
    let gaia_candidate = gaia("gaia_candidate");
    let gaia_other = gaia("gaia_other");

    env.set_cookie_accounts(vec![
        signed_in("primary@gmail.com", primary.clone()),
        signed_in("candidate@gmail.com", gaia_candidate.clone()),
        signed_in("other@example.com", gaia_other.clone()),
    ]);
    env.preview
        .set_preferred_account_for_switching(Some(AccountPreviewPreference {
            gaia_id: gaia_candidate.clone(),
        }));

    let recorder = env.recorder(true, None);

    let expect_next_daily_emission = |expected: GoogleWebMostActiveAccount| {
        let histograms = env.histograms();
        env.fast_forward_by(TimeDelta::from_days(1));
        histograms.expect_unique_sample(MOST_ACTIVE, most(expected));
    };

    // All 0 active days -> kNoUsage.
    expect_next_daily_emission(GoogleWebMostActiveAccount::NoUsage);

    // other=1, candidate=0, primary=0 -> kOtherAccount.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/2/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::OtherAccount);

    // other=1, candidate=1, primary=0 -> tie breaks to candidate.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::SwitchingCandidate);

    // other=1, candidate=1, primary=1 -> three-way tie breaks to primary.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::PrimaryAccount);

    // candidate=2, other=1, primary=1 -> kSwitchingCandidate.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::SwitchingCandidate);

    // candidate=2, other=2, primary=1 -> tie breaks to candidate.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/2/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::SwitchingCandidate);

    // other=3, candidate=2, primary=1 -> kOtherAccount.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/2/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::OtherAccount);

    // primary reaches 3 (tie with other=3) -> breaks to primary.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    env.fast_forward_by(TimeDelta::from_days(1));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    expect_next_daily_emission(GoogleWebMostActiveAccount::PrimaryAccount);
}

#[test]
fn signed_out_profile_does_not_record_or_emit_metrics() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    let histograms = env.histograms();
    let recorder = env.recorder(true, None);

    // Signed-out profiles must not record local prefs, start the timer, or emit
    // UMA.
    assert!(env
        .prefs
        .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
        .is_null());
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    env.fast_forward_by(TimeDelta::from_days(2));

    assert!(env
        .prefs
        .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
        .is_null());
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );
    assert!(!env.prefs.has_account_prefs(&gaia_0));

    histograms.expect_total_count(MOST_ACTIVE, 0);
    histograms.expect_total_count(PRIMARY_LAST28, 0);
    histograms.expect_total_count(UNPARAM_LAST28, 0);

    // After signing in, the timer starts (with a 24h initial delay) and new
    // interactions are recorded and emitted on the next daily tick without
    // backfilling pre-signin activity.
    env.sign_in_primary(gaia_0.clone());
    recorder.on_primary_account_changed(PrimaryAccountChangeType::Set);
    assert!(!env
        .prefs
        .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
        .is_null());
    recorder.record_url_interaction(&url("https://drive.google.com/drive/u/0/"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        1
    );

    env.fast_forward_by(TimeDelta::from_days(1));

    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(
        &profile1(MOST_ACTIVE),
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(PRIMARY_LAST28, 1);

    // Signing out stops the timer and clears the timer timestamp and
    // unparameterized prefs so no further emissions occur while signed out and
    // stale unparameterized history does not leak across sign-ins.
    env.identity.clear_primary_account();
    recorder.on_primary_account_changed(PrimaryAccountChangeType::Cleared);
    assert!(env
        .prefs
        .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
        .is_null());
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        0
    );
    env.fast_forward_by(TimeDelta::from_days(2));
    histograms.expect_total_count(MOST_ACTIVE, 1);
}

#[test]
fn records_and_emits_when_primary_account_has_invalid_credentials() {
    let env = Env::new();
    let gaia_primary = env.sign_in_primary(gaia("gaia_primary"));
    // The recorder reads no token state, so an invalid refresh token for the
    // primary account leaves every input of the recorder as it was.
    env.set_cookie_accounts(vec![signed_in("primary@gmail.com", gaia_primary.clone())]);

    let histograms = env.histograms();
    let recorder = env.recorder(true, None);

    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_primary), 1);

    env.fast_forward_by(TimeDelta::from_days(1));

    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(PRIMARY_LAST28, 1);
}

#[test]
fn daily_timer_delays_initial_emission_by_24_hours_then_emits_daily() {
    let env = Env::new();
    let primary = env.sign_in_primary(gaia("gaia_primary"));
    env.set_cookie_accounts(vec![signed_in("primary@gmail.com", primary.clone())]);
    env.preview.set_preferred_account_for_switching(None);

    let histograms = env.histograms();
    let recorder_slot: Rc<RefCell<Option<Weak<GoogleWebAccountAlignmentRecorder>>>> =
        Rc::new(RefCell::new(None));
    let before_emit_calls = Rc::new(Cell::new(0));
    let before_emit: Box<dyn Fn()> = {
        let slot = recorder_slot.clone();
        let calls = before_emit_calls.clone();
        Box::new(move || {
            calls.set(calls.get() + 1);
            // Simulate sweeping a currently visible tab right before emission.
            let recorder = slot.borrow().as_ref().and_then(Weak::upgrade);
            if let Some(recorder) = recorder {
                recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
            }
        })
    };
    let recorder = env.recorder(true, Some(before_emit));
    *recorder_slot.borrow_mut() = Some(Rc::downgrade(&recorder));

    // First startup (no prior recorded time) delays emission by 24h instead of
    // emitting an empty Day 0 sample before tabs are visited.
    assert_eq!(before_emit_calls.get(), 0);
    assert!(!env
        .prefs
        .get_time(GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME)
        .is_null());
    histograms.expect_total_count(MOST_ACTIVE, 0);

    // Record unparameterized usage during Day 0, then advance 24h; the
    // pre-emission callback also records primary usage before snapshotting.
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));
    env.fast_forward_by(TimeDelta::from_days(1));

    assert_eq!(before_emit_calls.get(), 1);
    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(
        &profile1(MOST_ACTIVE),
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(PRIMARY_LAST28, 1);
    histograms.expect_unique_sample(UNPARAM_LAST28, 1);

    // Switching-candidate cohort histograms are not emitted without a candidate.
    histograms.expect_total_count(MOST_ACTIVE_WITH_CANDIDATE, 0);
    histograms.expect_total_count(PRIMARY_WITH_CANDIDATE, 0);
    histograms.expect_total_count(CANDIDATE_LAST28, 0);
    histograms.expect_total_count(UNPARAM_WITH_CANDIDATE, 0);
}

#[test]
fn daily_timer_emits_switching_candidate_slice_only_for_non_primary_candidate() {
    let env = Env::new();
    let primary = env.sign_in_primary(gaia("gaia_primary"));
    let gaia_candidate = gaia("gaia_candidate");
    env.set_cookie_accounts(vec![
        signed_in("primary@gmail.com", primary.clone()),
        signed_in("candidate@gmail.com", gaia_candidate.clone()),
    ]);

    let recorder = env.recorder(true, None);

    // Day 0: primary=1, candidate=1, unparameterized=1.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc/edit"));

    // A candidate equal to the primary account must NOT trigger the switching
    // candidate slice.
    env.preview
        .set_preferred_account_for_switching(Some(AccountPreviewPreference {
            gaia_id: primary.clone(),
        }));
    {
        let histograms = env.histograms();
        env.fast_forward_by(TimeDelta::from_days(1));
        histograms.expect_unique_sample(
            MOST_ACTIVE,
            most(GoogleWebMostActiveAccount::PrimaryAccount),
        );
        histograms.expect_total_count(MOST_ACTIVE_WITH_CANDIDATE, 0);
        histograms.expect_total_count(PRIMARY_WITH_CANDIDATE, 0);
        histograms.expect_total_count(CANDIDATE_LAST28, 0);
        histograms.expect_total_count(UNPARAM_WITH_CANDIDATE, 0);
    }

    // Day 1: candidate gains a second day (primary=1, candidate=2) and becomes
    // the preferred non-primary switching candidate.
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    env.preview
        .set_preferred_account_for_switching(Some(AccountPreviewPreference {
            gaia_id: gaia_candidate.clone(),
        }));
    {
        let histograms = env.histograms();
        env.fast_forward_by(TimeDelta::from_days(1));

        histograms.expect_unique_sample(
            MOST_ACTIVE,
            most(GoogleWebMostActiveAccount::SwitchingCandidate),
        );
        histograms.expect_unique_sample(
            MOST_ACTIVE_WITH_CANDIDATE,
            most(GoogleWebMostActiveAccount::SwitchingCandidate),
        );
        histograms.expect_unique_sample(
            &profile1(MOST_ACTIVE_WITH_CANDIDATE),
            most(GoogleWebMostActiveAccount::SwitchingCandidate),
        );
        histograms.expect_unique_sample(PRIMARY_LAST28, 1);
        histograms.expect_unique_sample(PRIMARY_WITH_CANDIDATE, 1);
        histograms.expect_unique_sample(CANDIDATE_LAST28, 2);
        histograms.expect_unique_sample(&profile1(CANDIDATE_LAST28), 2);
        histograms.expect_unique_sample(UNPARAM_LAST28, 1);
        histograms.expect_unique_sample(UNPARAM_WITH_CANDIDATE, 1);
    }
}

#[test]
fn cookie_jar_reordering_preserves_gaia_id_keyed_counts() {
    let env = Env::new();
    let gaia_personal = gaia("gaia_personal");
    let gaia_work = gaia("gaia_work");
    env.sign_in_primary(gaia_personal.clone());

    let recorder = env.recorder(false, None);

    // Day 0: cookie jar order [personal (index 0), work (index 1)].
    env.set_cookie_accounts(vec![
        signed_in("personal@gmail.com", gaia_personal.clone()),
        signed_in("work@example.com", gaia_work.clone()),
    ]);
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_personal), 1);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_work), 0);

    // Day 1: reorder cookie jar to [work (index 0), personal (index 1)].
    env.advance_clock(TimeDelta::from_days(1));
    env.set_cookie_accounts(vec![
        signed_in("work@example.com", gaia_work.clone()),
        signed_in("personal@gmail.com", gaia_personal.clone()),
    ]);
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/1/#inbox"));
    recorder.record_url_interaction(&url("https://calendar.google.com/calendar/u/0/r"));

    assert_eq!(recorder.get_active_days_last_28_days(&gaia_personal), 2);
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_work), 1);
}

#[test]
fn shutdown_stops_daily_timer_cleanly() {
    let env = Env::new();
    env.sign_in_primary(gaia("gaia_primary"));

    let histograms = env.histograms();
    let recorder = env.recorder(true, None);

    env.fast_forward_by(TimeDelta::from_days(1));
    histograms.expect_total_count(MOST_ACTIVE, 1);

    recorder.shutdown();

    env.fast_forward_by(TimeDelta::from_days(2));
    histograms.expect_total_count(MOST_ACTIVE, 1);
}

#[test]
fn daily_timer_waits_for_refresh_tokens_loaded_before_emitting() {
    let env = Env::new();
    env.sign_in_primary(gaia("gaia_primary"));
    let gaia_other = gaia("gaia_other");
    env.identity
        .make_account_available(gaia_other.clone(), false);

    // Persist prior usage and a stale timer timestamp so startup emission is due
    // once refresh tokens finish loading, verifying it sees refresh-token
    // accounts to classify `other` as `kOtherAccount`.
    env.prefs.set_time(
        GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
        env.now() - TimeDelta::from_days(1),
    );
    env.prefs
        .set_google_web_active_days(&gaia_other, 0b11, env.today());

    env.identity.reset_to_accounts_not_yet_loaded();
    assert!(!env.identity.refresh_tokens_loaded());

    let histograms = env.histograms();
    let quit = Rc::new(Cell::new(false));
    let before_emit: Box<dyn Fn()> = {
        let quit = quit.clone();
        Box::new(move || quit.set(true))
    };
    let recorder = env.recorder(true, Some(before_emit));

    // Must not emit before refresh tokens finish loading.
    histograms.expect_total_count(MOST_ACTIVE, 0);

    env.identity.reload_accounts_from_disk();
    env.identity.wait_for_refresh_tokens_loaded();
    recorder.on_refresh_tokens_loaded();
    // The run loop: the posted emission runs now.
    env.scheduler.run_posted_tasks();

    assert!(quit.get());
    histograms.expect_unique_sample(MOST_ACTIVE, most(GoogleWebMostActiveAccount::OtherAccount));
}

#[test]
fn records_again_on_same_utc_day_after_signin_prefs_pruned() {
    let env = Env::new();
    let gaia_0 = gaia("gaia_0");
    env.sign_in_primary(gaia_0.clone());
    env.set_cookie_accounts(vec![signed_in("personal@gmail.com", gaia_0.clone())]);

    let recorder = env.recorder(true, None);

    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);

    // Simulate SigninPrefs pruning, then a new interaction on the same UTC day.
    env.prefs.remove_all_account_prefs();
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 0);

    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    assert_eq!(recorder.get_active_days_last_28_days(&gaia_0), 1);
}

#[test]
fn does_not_trigger_network_fetch_when_cookie_jar_is_stale() {
    // The recorder has no loader, so no request is made here. The C++ test
    // checks that no request is pending. That check has no counterpart in the
    // port, and the other assertions are kept.
    let env = Env::new();
    env.sign_in_primary(gaia("gaia_0"));

    let histograms = env.histograms();
    let recorder = env.recorder(true, None);

    recorder.record_url_interaction(&url("https://example.com/page"));
    recorder.record_url_interaction(&url("https://docs.google.com/document/d/abc"));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
    recorder.record_url_interaction(&url("https://mail.google.com/mail/?authuser=0"));
    env.fast_forward_by(TimeDelta::from_days(1));

    histograms.expect_unique_sample(MOST_ACTIVE, most(GoogleWebMostActiveAccount::NoUsage));
    assert_eq!(
        recorder.get_unparameterized_non_search_active_days_last_28_days(),
        1
    );
}

#[test]
fn cold_startup_waits_for_in_flight_switching_candidate_refresh_before_emitting() {
    let env = Env::new();
    let primary = env.sign_in_primary(gaia("gaia_primary"));
    let gaia_candidate = gaia("gaia_candidate");
    env.set_cookie_accounts(vec![
        signed_in("primary@gmail.com", primary.clone()),
        signed_in("candidate@gmail.com", gaia_candidate.clone()),
    ]);

    // Simulate a >=24h cold startup where primary has 3 active days, switching
    // candidate has 15 active days, and `AccountPreviewDataService`'s 24h
    // refresh cleared the stored switching preference while its batch fetch is
    // in flight.
    let today = env.today();
    env.prefs.set_google_web_active_days(&primary, 0b111, today);
    env.prefs
        .set_google_web_active_days(&gaia_candidate, (1 << 15) - 1, today);
    env.prefs
        .set_integer(GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK, 0b11);
    env.prefs
        .set_time(GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY, today);
    env.prefs.set_time(
        GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
        env.now() - TimeDelta::from_days(1),
    );

    env.preview.set_preferred_account_for_switching(None);
    env.preview.set_defer_switching_account_requests(true);

    let histograms = env.histograms();
    let _recorder = env.recorder(true, None);

    // Emission must wait for the in-flight batch fetch rather than emitting
    // `kOtherAccount` with zero `.WithSwitchingCandidate` samples.
    assert!(env.preview.has_pending_switching_account_requests());
    assert_eq!(
        env.preview.last_switching_account_request_timeout(),
        Some(SWITCHING_CANDIDATE_FETCH_TIMEOUT)
    );
    histograms.expect_total_count(MOST_ACTIVE, 0);

    // Once the batch refresh completes, emission uses the resolved switching
    // candidate and populates all `.WithSwitchingCandidate` histograms.
    env.preview
        .run_pending_switching_account_requests(Some(AccountPreviewPreference {
            gaia_id: gaia_candidate.clone(),
        }));

    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::SwitchingCandidate),
    );
    histograms.expect_unique_sample(
        MOST_ACTIVE_WITH_CANDIDATE,
        most(GoogleWebMostActiveAccount::SwitchingCandidate),
    );
    histograms.expect_unique_sample(PRIMARY_WITH_CANDIDATE, 3);
    histograms.expect_unique_sample(CANDIDATE_LAST28, 15);
    histograms.expect_unique_sample(UNPARAM_WITH_CANDIDATE, 2);
}

#[test]
fn sign_out_cancels_pending_switching_candidate_emission() {
    let env = Env::new();
    let _primary = env.sign_in_primary(gaia("gaia_primary"));
    let gaia_candidate = gaia("gaia_candidate");
    env.prefs.set_time(
        GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
        env.now() - TimeDelta::from_days(1),
    );
    env.preview.set_defer_switching_account_requests(true);

    let histograms = env.histograms();
    let recorder = env.recorder(true, None);
    assert!(env.preview.has_pending_switching_account_requests());

    env.identity.clear_primary_account();
    recorder.on_primary_account_changed(PrimaryAccountChangeType::Cleared);
    env.preview
        .run_pending_switching_account_requests(Some(AccountPreviewPreference {
            gaia_id: gaia_candidate.clone(),
        }));

    histograms.expect_total_count(MOST_ACTIVE, 0);
}

#[test]
fn null_account_preview_data_service_emits_asynchronously() {
    let env = Env::new();
    let primary = env.sign_in_primary(gaia("gaia_primary"));
    env.set_cookie_accounts(vec![signed_in("primary@gmail.com", primary.clone())]);
    env.prefs.set_time(
        GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME,
        env.now() - TimeDelta::from_days(1),
    );

    let histograms = env.histograms();
    let recorder_slot: Rc<RefCell<Option<Weak<GoogleWebAccountAlignmentRecorder>>>> =
        Rc::new(RefCell::new(None));
    let before_emit_calls = Rc::new(Cell::new(0));
    let before_emit: Box<dyn Fn()> = {
        let slot = recorder_slot.clone();
        let calls = before_emit_calls.clone();
        Box::new(move || {
            calls.set(calls.get() + 1);
            let recorder = slot.borrow().as_ref().and_then(Weak::upgrade);
            let recorder = recorder.expect("the recorder is alive during emission");
            recorder.record_url_interaction(&url("https://mail.google.com/mail/u/0/#inbox"));
        })
    };
    let recorder = env.recorder(false, Some(before_emit));
    *recorder_slot.borrow_mut() = Some(Rc::downgrade(&recorder));

    // Must not run `before_emit_callback_` synchronously inside the constructor.
    assert_eq!(before_emit_calls.get(), 0);
    histograms.expect_total_count(MOST_ACTIVE, 0);

    env.scheduler.run_posted_tasks();

    assert_eq!(before_emit_calls.get(), 1);
    histograms.expect_unique_sample(
        MOST_ACTIVE,
        most(GoogleWebMostActiveAccount::PrimaryAccount),
    );
    histograms.expect_unique_sample(PRIMARY_LAST28, 1);
    histograms.expect_total_count(MOST_ACTIVE_WITH_CANDIDATE, 0);
}
