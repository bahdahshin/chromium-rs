// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/caching_cert_verifier.h` and
//! `net/cert/caching_cert_verifier.cc`: a certificate verifier that caches
//! results for a limited time.
//!
//! The cache is shared with the observers of the inner verifier and of the
//! certificate database. Those observers must be `Send + Sync` (the
//! `CertVerifier::Observer` trait requires it), so the shared state is behind an
//! `Arc<Mutex<_>>`. The inner verifier is a `Box<dyn CertVerifier>` and is kept
//! in the struct, as in C++.
//!
//! The result of a verification is shared between the caller and the verifier
//! through [`SharedVerifyResult`], a handle to one `CertVerifyResult`. The
//! `CertVerifier::verify` method only borrows its output for the call, so an
//! asynchronous completion can only write the result through a handle that
//! outlives the call. The C++ keeps a raw pointer to the caller's
//! `CertVerifyResult` for the same purpose.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s1::url_util::{is_google_host, is_google_host_with_alpn_h3};
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::features::{CACHE_CERT_VERIFICATION, CACHE_CERT_VERIFICATION_TTL_SECS};
use net_cert_s1::cert_verifier::{
    CertVerifier, Config, Observer, Request, RequestParams, VerifiedCertCallback,
};
use net_cert_s2::cert_database::{self, CertDatabaseObserver};
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s2::expiring_cache::{ExpirationCompare, ExpiringCache};
use net_ssl_s1::x509_certificate::X509Certificate;

/// `kMaxCacheEntries`: the maximum number of entries of the cache.
pub const MAX_CACHE_ENTRIES: usize = 256;

/// The `CertVerifyResult` of one verification, shared between the caller and
/// the verifier. This is the `VerifyResult` type of [`CachingCertVerifier`],
/// and the inner verifier must use the same type, so that its asynchronous
/// result reaches the caller's storage.
pub type SharedVerifyResult = Rc<RefCell<CertVerifyResult>>;

/// `CachingCertVerifier::CachedResult`: the result of a verification.
#[derive(Clone, Debug)]
pub struct CachedResult {
    /// The return value of `CertVerifier::Verify`.
    pub error: i32,
    /// The output of `CertVerifier::Verify`.
    pub result: CertVerifyResult,
}

impl Default for CachedResult {
    /// `CachedResult()`: the error defaults to `ERR_FAILED`.
    fn default() -> Self {
        Self {
            error: ERR_FAILED,
            result: CertVerifyResult::default(),
        }
    }
}

/// `CachingCertVerifier::CacheValidityPeriod`. A verification time is a point,
/// with `verification_time == expiration_time`. A cache entry has a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheValidityPeriod {
    pub verification_time: Time,
    pub expiration_time: Time,
}

impl CacheValidityPeriod {
    /// `CacheValidityPeriod(base::Time now)`.
    pub fn new(now: Time) -> Self {
        Self {
            verification_time: now,
            expiration_time: now,
        }
    }

    /// `CacheValidityPeriod(base::Time now, base::Time expiration)`.
    pub fn with_expiration(now: Time, expiration: Time) -> Self {
        Self {
            verification_time: now,
            expiration_time: expiration,
        }
    }
}

/// `CachingCertVerifier::CacheExpirationFunctor`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CacheExpirationFunctor;

impl ExpirationCompare<CacheValidityPeriod> for CacheExpirationFunctor {
    /// `operator()(now, expiration)`: true iff `now` is within the validity
    /// period of `expiration`.
    ///
    /// The clock may move either way. A clock that moves forward past the
    /// range, or back before it, makes the entry expire, so the certificate is
    /// verified again.
    fn less(&self, now: &CacheValidityPeriod, expiration: &CacheValidityPeriod) -> bool {
        // `now` only ever holds one time, so that the C++ `DCHECK_EQ` holds.
        debug_assert!(now.verification_time == now.expiration_time);
        now.verification_time >= expiration.verification_time
            && now.verification_time < expiration.expiration_time
    }
}

/// The cache and its counters. Observers and completion callbacks hold this
/// through an `Arc`, as the C++ holds `this`.
#[derive(Debug)]
struct State {
    features: FeatureList,
    config_id: u32,
    cache: ExpiringCache<RequestParams, CachedResult, CacheValidityPeriod, CacheExpirationFunctor>,
    requests: u64,
    cache_hits: u64,
}

impl State {
    /// `config_id_++` followed by `ClearCache()`, as in `OnCertVerifierChanged`,
    /// `OnTrustStoreChanged` and `SetConfig`. The C++ counter is a `uint32_t`,
    /// which wraps around, so this wraps too.
    fn config_changed(&mut self) {
        self.config_id = self.config_id.wrapping_add(1);
        self.cache.clear();
    }

    fn new(features: FeatureList) -> Self {
        Self {
            features,
            config_id: 0,
            cache: ExpiringCache::with_parts(
                MAX_CACHE_ENTRIES,
                CacheExpirationFunctor,
                net_http_s2::expiring_cache::NoopEvictionHandler,
            ),
            requests: 0,
            cache_hits: 0,
        }
    }

    /// `AddResultToCache`: adds a result that started at `start_time` with
    /// configuration `config_id`. Nothing is added if the feature is off, or if
    /// the configuration changed after the verification started.
    fn add_result_to_cache(
        &mut self,
        config_id: u32,
        params: &RequestParams,
        start_time: Time,
        verify_result: &CertVerifyResult,
        error: i32,
    ) {
        if !self.features.is_enabled(&CACHE_CERT_VERIFICATION) {
            return;
        }
        // If the configuration has changed since this verification was
        // started, don't add it to the cache.
        if config_id != self.config_id {
            return;
        }
        // The validity starts at the time that validation started, not when it
        // ended, so that a clock change during validation does not extend the
        // result. See the C++ comments for the reasoning.
        let cached_result = CachedResult {
            error,
            result: verify_result.clone(),
        };
        let ttl = clamp_ttl(TimeDelta::from_secs(i64::from(
            CACHE_CERT_VERIFICATION_TTL_SECS.get(&self.features),
        )));
        self.cache.put(
            params.clone(),
            cached_result,
            &CacheValidityPeriod::new(start_time),
            CacheValidityPeriod::with_expiration(start_time, start_time + ttl),
        );
    }
}

/// `std::clamp(base::Seconds(ttl_secs), base::Seconds(0), base::Minutes(30))`.
fn clamp_ttl(ttl: TimeDelta) -> TimeDelta {
    let lower = TimeDelta::from_secs(0);
    let upper = TimeDelta::from_secs(30 * 60);
    if ttl < lower {
        lower
    } else if ttl > upper {
        upper
    } else {
        ttl
    }
}

/// Locks the shared state. A poisoned lock is used anyway, since the state is
/// only counters and a cache.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `base::Clock` for the wall clock and the monotonic clock of the process.
#[derive(Clone, Copy, Debug, Default)]
struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_micros())
            .unwrap_or(0);
        let micros = i64::try_from(since_epoch).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = ORIGIN.get_or_init(Instant::now);
        let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// The state of one verification that went to the inner verifier. The
/// completion callback of the inner verifier holds a copy of it, as the C++
/// `BindOnce` holds `this` and the parameters.
#[derive(Clone)]
struct PendingRequest {
    state: Arc<Mutex<State>>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    config_id: u32,
    params: RequestParams,
    start_time: Time,
    start_ticks: TimeTicks,
    verify_result: SharedVerifyResult,
}

impl PendingRequest {
    /// The histograms of the time of one verification. `prefix` is `Sync` or
    /// `Async`, as in the C++ names.
    fn record_verify_time(&self, prefix: &str) {
        let verify_time = self.clock.now_ticks() - self.start_ticks;
        let millis = verify_time.in_millis();
        let hostname = self.params.hostname();
        self.histograms.record(
            &format!("Net.CachingCertVerifier.{prefix}.UncachedVerifyTime"),
            millis,
        );
        if is_google_host(hostname) {
            if is_google_host_with_alpn_h3(hostname) {
                self.histograms.record(
                    &format!(
                        "Net.CachingCertVerifier.{prefix}.UncachedVerifyTime.GoogleWithAlpnH3"
                    ),
                    millis,
                );
            }
            self.histograms.record(
                &format!("Net.CachingCertVerifier.{prefix}.UncachedVerifyTime.Google"),
                millis,
            );
        }
    }

    /// `AddResultToCache` with the result that the verifier has written into
    /// the shared storage.
    fn add_to_cache(&self, error: i32) {
        let result = self.verify_result.borrow().clone();
        lock(&self.state).add_result_to_cache(
            self.config_id,
            &self.params,
            self.start_time,
            &result,
            error,
        );
    }

    /// `CachingCertVerifier::OnRequestFinished`: adds the result to the cache,
    /// and then runs the caller's callback.
    fn on_request_finished(self, callback: CompletionOnceCallback, error: i32) {
        self.record_verify_time("Async");
        self.add_to_cache(error);
        // Now chain to the user's callback, which may delete the verifier.
        callback(error);
    }
}

/// The observer of the inner verifier: `CertVerifier::Observer` with
/// `OnCertVerifierChanged`.
struct VerifierObserver {
    state: Arc<Mutex<State>>,
}

impl Observer for VerifierObserver {
    fn on_cert_verifier_changed(&self) {
        lock(&self.state).config_changed();
    }
}

/// The observer of the certificate database: `CertDatabase::Observer` with
/// `OnTrustStoreChanged`.
struct DatabaseObserver {
    state: Arc<Mutex<State>>,
}

impl CertDatabaseObserver for DatabaseObserver {
    fn on_trust_store_changed(&self) {
        lock(&self.state).config_changed();
    }
}

/// `net::CachingCertVerifier`.
pub struct CachingCertVerifier {
    verifier: Box<dyn CertVerifier<VerifyResult = SharedVerifyResult>>,
    state: Arc<Mutex<State>>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    verifier_observer: Arc<dyn Observer>,
    database_observer: Rc<dyn CertDatabaseObserver>,
}

impl CachingCertVerifier {
    /// `CachingCertVerifier(std::unique_ptr<CertVerifier> verifier)`.
    ///
    /// `features` is the feature list that the C++ reads from the global one.
    /// `histograms` receives the metrics. The verifier is registered as an
    /// observer of `verifier` and of the certificate database. The times come
    /// from the system clocks.
    pub fn new(
        verifier: Box<dyn CertVerifier<VerifyResult = SharedVerifyResult>>,
        features: FeatureList,
        histograms: Histograms,
    ) -> Self {
        Self::with_clock(verifier, features, histograms, Rc::new(SystemClock))
    }

    /// The same as [`CachingCertVerifier::new`], with the clock that gives the
    /// times of the verifications and of the cache entries.
    pub fn with_clock(
        verifier: Box<dyn CertVerifier<VerifyResult = SharedVerifyResult>>,
        features: FeatureList,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let state = Arc::new(Mutex::new(State::new(features)));
        let verifier_observer: Arc<dyn Observer> = Arc::new(VerifierObserver {
            state: Arc::clone(&state),
        });
        let database_observer: Rc<dyn CertDatabaseObserver> = Rc::new(DatabaseObserver {
            state: Arc::clone(&state),
        });
        verifier.add_observer(&verifier_observer);
        cert_database::get_instance().add_observer(&database_observer);
        Self {
            verifier,
            state,
            histograms,
            clock,
            verifier_observer,
            database_observer,
        }
    }

    /// `CachingCertVerifier::Verify2QwacBinding`. 2-QWAC binding verifications
    /// are not cached, so the call goes straight to the inner verifier.
    pub fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn X509Certificate>,
        callback: VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    ) {
        self.verifier
            .verify_2qwac_binding(binding, hostname, tls_cert, callback, net_log);
    }

    /// `CachingCertVerifier::SetConfig`: the inner verifier takes the new
    /// configuration, and the cache is cleared with a new configuration ID.
    pub fn set_config(&self, config: &Config) {
        self.verifier.set_config(config);
        lock(&self.state).config_changed();
    }

    /// `CachingCertVerifier::AddObserver`: forwarded to the inner verifier.
    pub fn add_observer(&self, observer: &Arc<dyn Observer>) {
        self.verifier.add_observer(observer);
    }

    /// `CachingCertVerifier::RemoveObserver`: forwarded to the inner verifier.
    pub fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        self.verifier.remove_observer(observer);
    }

    /// `CachingCertVerifier::OnCertVerifierChanged`. The same as the observer
    /// method, for callers that hold the verifier directly.
    pub fn on_cert_verifier_changed(&self) {
        self.verifier_observer.on_cert_verifier_changed();
    }

    /// `CachingCertVerifier::OnTrustStoreChanged`.
    pub fn on_trust_store_changed(&self) {
        self.database_observer.on_trust_store_changed();
    }

    /// `CachingCertVerifier::AddResultToCache`.
    pub fn add_result_to_cache(
        &self,
        config_id: u32,
        params: &RequestParams,
        start_time: Time,
        verify_result: &CertVerifyResult,
        error: i32,
    ) {
        lock(&self.state).add_result_to_cache(config_id, params, start_time, verify_result, error);
    }

    /// `CachingCertVerifier::ClearCache`. For unit testing in C++.
    pub fn clear_cache(&self) {
        lock(&self.state).cache.clear();
    }

    /// `CachingCertVerifier::GetCacheSize`. For unit testing in C++.
    pub fn get_cache_size(&self) -> usize {
        lock(&self.state).cache.size()
    }

    /// `CachingCertVerifier::cache_hits`. For unit testing in C++.
    pub fn cache_hits(&self) -> u64 {
        lock(&self.state).cache_hits
    }

    /// `CachingCertVerifier::requests`. For unit testing in C++.
    pub fn requests(&self) -> u64 {
        lock(&self.state).requests
    }

    /// The histograms that this verifier records to.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }
}

impl CertVerifier for CachingCertVerifier {
    type VerifyResult = SharedVerifyResult;

    /// `CachingCertVerifier::Verify`.
    fn verify(
        &self,
        params: &RequestParams,
        verify_result: &mut SharedVerifyResult,
        callback: CompletionOnceCallback,
        out_req: &mut Option<Box<dyn Request>>,
        net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        *out_req = None;

        let now = self.clock.now();
        let (config_id, cached) = {
            let mut state = lock(&self.state);
            state.requests += 1;
            let cached = state
                .cache
                .get(params, &CacheValidityPeriod::new(now))
                .map(|entry| (entry.error, entry.result.clone()));
            (state.config_id, cached)
        };
        self.histograms.record(
            "Net.CachingCertVerifier.CacheHit",
            i64::from(cached.is_some()),
        );
        if is_google_host(params.hostname()) {
            if is_google_host_with_alpn_h3(params.hostname()) {
                self.histograms.record(
                    "Net.CachingCertVerifier.CacheHit.GoogleWithAlpnH3",
                    i64::from(cached.is_some()),
                );
            }
            self.histograms.record(
                "Net.CachingCertVerifier.CacheHit.Google",
                i64::from(cached.is_some()),
            );
        }
        if let Some((error, result)) = cached {
            lock(&self.state).cache_hits += 1;
            *verify_result.borrow_mut() = result;
            return error;
        }

        // Use the monotonic clock to measure the duration of the verification,
        // and the wall clock for the expiry of the cache entries.
        let start_time = now;
        let start_ticks = self.clock.now_ticks();
        let pending = PendingRequest {
            state: Arc::clone(&self.state),
            histograms: self.histograms.clone(),
            clock: Rc::clone(&self.clock),
            config_id,
            params: params.clone(),
            start_time,
            start_ticks,
            verify_result: Rc::clone(verify_result),
        };
        // The inner verifier writes into the same storage as the caller, so an
        // asynchronous completion fills the caller's result.
        let mut inner_result = Rc::clone(verify_result);
        let completion = pending.clone();
        let caching_callback: CompletionOnceCallback =
            Box::new(move |error| completion.on_request_finished(callback, error));
        let result = self.verifier.verify(
            params,
            &mut inner_result,
            caching_callback,
            out_req,
            net_log,
        );
        if result != ERR_IO_PENDING {
            // Synchronous completion; add directly to cache.
            pending.record_verify_time("Sync");
            pending.add_to_cache(result);
        }
        result
    }

    /// `CachingCertVerifier::Verify2QwacBinding`.
    fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn X509Certificate>,
        callback: VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    ) {
        CachingCertVerifier::verify_2qwac_binding(
            self, binding, hostname, tls_cert, callback, net_log,
        );
    }

    /// `CachingCertVerifier::SetConfig`.
    fn set_config(&self, config: &Config) {
        CachingCertVerifier::set_config(self, config);
    }

    /// `CachingCertVerifier::AddObserver`.
    fn add_observer(&self, observer: &Arc<dyn Observer>) {
        CachingCertVerifier::add_observer(self, observer);
    }

    /// `CachingCertVerifier::RemoveObserver`.
    fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        CachingCertVerifier::remove_observer(self, observer);
    }
}

impl Drop for CachingCertVerifier {
    /// `~CachingCertVerifier`: removes this verifier from the certificate
    /// database and from the inner verifier.
    fn drop(&mut self) {
        cert_database::get_instance().remove_observer(&self.database_observer);
        self.verifier.remove_observer(&self.verifier_observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Weak;

    use chromium_base::time::TestClock;
    use net_base_s2::net_error_list::ERR_CERT_AUTHORITY_INVALID;
    use net_cert_s1::cert_verifier::Request;
    use net_cert_s2::cert_status_flags::CERT_STATUS_AUTHORITY_INVALID;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use third_party_api::crypto::{Digest, HashKind};

    /// The inner verifier of `ObserverIsForwarded`. It keeps its observers,
    /// as the C++ `MockCertVerifier` does, and it can tell them that the
    /// verifier changed. Its verification is not used by that test.
    struct ObserverOnlyVerifier {
        observers: Arc<Mutex<Vec<Weak<dyn Observer>>>>,
    }

    impl CertVerifier for ObserverOnlyVerifier {
        type VerifyResult = SharedVerifyResult;

        fn verify(
            &self,
            _params: &RequestParams,
            _verify_result: &mut SharedVerifyResult,
            _callback: CompletionOnceCallback,
            _out_req: &mut Option<Box<dyn Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            unreachable!("ObserverIsForwarded does not verify a certificate")
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn X509Certificate>,
            _callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            unreachable!("ObserverIsForwarded does not verify a certificate")
        }

        fn set_config(&self, _config: &Config) {
            unreachable!("ObserverIsForwarded does not set a configuration")
        }

        fn add_observer(&self, observer: &Arc<dyn Observer>) {
            lock_list(&self.observers).push(Arc::downgrade(observer));
        }

        fn remove_observer(&self, observer: &Arc<dyn Observer>) {
            lock_list(&self.observers).retain(|weak| match weak.upgrade() {
                Some(existing) => !Arc::ptr_eq(&existing, observer),
                None => false,
            });
        }
    }

    fn lock_list(list: &Mutex<Vec<Weak<dyn Observer>>>) -> MutexGuard<'_, Vec<Weak<dyn Observer>>> {
        list.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Counts the changes that it is told about.
    struct ChangeCounter {
        change_count: AtomicUsize,
    }

    impl Observer for ChangeCounter {
        fn on_cert_verifier_changed(&self) {
            self.change_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn observer_is_forwarded() {
        let observers = Arc::new(Mutex::new(Vec::new()));
        let cache_verifier = CachingCertVerifier::new(
            Box::new(ObserverOnlyVerifier {
                observers: Arc::clone(&observers),
            }),
            FeatureList::default(),
            Histograms::default(),
        );

        let counter = Arc::new(ChangeCounter {
            change_count: AtomicUsize::new(0),
        });
        let observer: Arc<dyn Observer> = counter.clone();
        cache_verifier.add_observer(&observer);
        assert_eq!(0, counter.change_count.load(Ordering::SeqCst));

        // A change on the wrapped verifier is forwarded to the observers that
        // were added to the CachingCertVerifier.
        let registered: Vec<Arc<dyn Observer>> = lock_list(&observers)
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in &registered {
            observer.on_cert_verifier_changed();
        }
        assert_eq!(1, counter.change_count.load(Ordering::SeqCst));

        cache_verifier.remove_observer(&observer);
    }

    #[test]
    fn expiration_functor_is_a_validity_range() {
        let functor = CacheExpirationFunctor;
        let start = Time::UNIX_EPOCH + TimeDelta::from_secs(100);
        let entry = CacheValidityPeriod::with_expiration(start, start + TimeDelta::from_secs(10));
        assert!(functor.less(&CacheValidityPeriod::new(start), &entry));
        assert!(functor.less(
            &CacheValidityPeriod::new(start + TimeDelta::from_secs(9)),
            &entry
        ));
        // The range excludes its end.
        assert!(!functor.less(
            &CacheValidityPeriod::new(start + TimeDelta::from_secs(10)),
            &entry
        ));
        // A clock that moved back before the start also expires the entry.
        assert!(!functor.less(
            &CacheValidityPeriod::new(start - TimeDelta::from_secs(1)),
            &entry
        ));
    }

    #[test]
    fn ttl_is_clamped_to_thirty_minutes() {
        assert_eq!(TimeDelta::from_secs(0), clamp_ttl(TimeDelta::from_secs(-5)));
        assert_eq!(
            TimeDelta::from_secs(60),
            clamp_ttl(TimeDelta::from_secs(60))
        );
        assert_eq!(
            TimeDelta::from_secs(1800),
            clamp_ttl(TimeDelta::from_secs(7200))
        );
    }

    #[test]
    fn config_id_wraps_like_the_uint32_counter() {
        let cache_verifier = CachingCertVerifier::new(
            Box::new(ObserverOnlyVerifier {
                observers: Arc::new(Mutex::new(Vec::new())),
            }),
            FeatureList::default(),
            Histograms::default(),
        );
        lock(&cache_verifier.state).config_id = u32::MAX;
        cache_verifier.on_cert_verifier_changed();
        assert_eq!(0, lock(&cache_verifier.state).config_id);
        cache_verifier.on_trust_store_changed();
        assert_eq!(1, lock(&cache_verifier.state).config_id);
    }

    /// A certificate with one buffer. Its bytes are the identity, which is all
    /// the cache key reads.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    #[derive(Debug)]
    struct FakeCert {
        buffer: Arc<dyn CryptoBuffer>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl FakeCert {
        fn create(bytes: &[u8]) -> Arc<dyn X509Certificate> {
            Arc::new(Self {
                buffer: Arc::new(FakeBuffer(bytes.to_vec())),
                subject: CertPrincipal::default(),
                issuer: CertPrincipal::default(),
            })
        }
    }

    impl X509Certificate for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.issuer
        }
        fn valid_start(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn valid_expiry(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffer
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            std::slice::from_ref(&self.buffer)
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.buffer.bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.equals_excluding_chain(other)
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            true
        }
    }

    /// The key is the framed input itself. The comparisons of the cache only
    /// need the key to be injective, which the framing is.
    #[derive(Debug)]
    struct IdentityDigest;

    impl Digest for IdentityDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    fn params(hostname: &str) -> RequestParams {
        RequestParams::new(
            &IdentityDigest,
            FakeCert::create(b"ok-cert"),
            hostname,
            0,
            &[],
            &[],
        )
    }

    /// The state of the inner verifier of the tests below. The test changes it
    /// and reads it through a shared handle, since the verifier is boxed.
    #[derive(Default)]
    struct InnerState {
        /// The return value of the verifications.
        rv: Cell<i32>,
        /// Whether verifications complete later, through the callback.
        async_mode: Cell<bool>,
        /// The result that the verifications write.
        result: RefCell<CertVerifyResult>,
        /// Verifications that were called.
        calls: Cell<u32>,
        /// The storage and the callback of the verification that is pending.
        pending: RefCell<Option<(SharedVerifyResult, CompletionOnceCallback)>>,
    }

    impl InnerState {
        /// Completes the pending verification: the result is written into the
        /// storage that the verification was given, then the callback runs.
        fn complete_pending(&self) {
            let pending = self.pending.borrow_mut().take();
            if let Some((storage, callback)) = pending {
                *storage.borrow_mut() = self.result.borrow().clone();
                callback(self.rv.get());
            }
        }
    }

    /// The inner verifier. It is a `CertVerifier` with the shared result.
    struct FakeInner {
        state: Rc<InnerState>,
    }

    impl CertVerifier for FakeInner {
        type VerifyResult = SharedVerifyResult;

        fn verify(
            &self,
            _params: &RequestParams,
            verify_result: &mut SharedVerifyResult,
            callback: CompletionOnceCallback,
            out_req: &mut Option<Box<dyn Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            self.state.calls.set(self.state.calls.get() + 1);
            *out_req = None;
            if self.state.async_mode.get() {
                *self.state.pending.borrow_mut() = Some((Rc::clone(verify_result), callback));
                return ERR_IO_PENDING;
            }
            *verify_result.borrow_mut() = self.state.result.borrow().clone();
            self.state.rv.get()
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn X509Certificate>,
            _callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            unreachable!("these tests do not verify a binding")
        }

        fn set_config(&self, _config: &Config) {}

        fn add_observer(&self, _observer: &Arc<dyn Observer>) {}

        fn remove_observer(&self, _observer: &Arc<dyn Observer>) {}
    }

    fn new_verifier(state: &Rc<InnerState>, features: FeatureList) -> CachingCertVerifier {
        CachingCertVerifier::with_clock(
            Box::new(FakeInner {
                state: Rc::clone(state),
            }),
            features,
            Histograms::default(),
            Rc::new(TestClock::default()),
        )
    }

    fn new_verifier_with_clock(state: &Rc<InnerState>, clock: &TestClock) -> CachingCertVerifier {
        CachingCertVerifier::with_clock(
            Box::new(FakeInner {
                state: Rc::clone(state),
            }),
            FeatureList::default(),
            Histograms::default(),
            Rc::new(clock.clone()),
        )
    }

    /// Verifies `params` and returns the return value and the result.
    fn verify_once(
        verifier: &CachingCertVerifier,
        params: &RequestParams,
        callback: CompletionOnceCallback,
    ) -> (i32, CertVerifyResult) {
        let storage: SharedVerifyResult = Rc::new(RefCell::new(CertVerifyResult::default()));
        let mut handle = Rc::clone(&storage);
        let mut request = None;
        let rv = verifier.verify(
            params,
            &mut handle,
            callback,
            &mut request,
            &NetLogWithSource::default(),
        );
        assert!(request.is_none());
        let result = storage.borrow().clone();
        (rv, result)
    }

    fn noop() -> CompletionOnceCallback {
        Box::new(|_| {})
    }

    #[test]
    fn sync_result_is_cached_and_then_hit() {
        let state = Rc::new(InnerState::default());
        state.rv.set(ERR_CERT_AUTHORITY_INVALID);
        state.result.borrow_mut().cert_status = CERT_STATUS_AUTHORITY_INVALID;
        let verifier = new_verifier(&state, FeatureList::default());
        let params = params("www.example.com");

        let (rv, result) = verify_once(&verifier, &params, noop());
        assert_eq!(ERR_CERT_AUTHORITY_INVALID, rv);
        assert_eq!(CERT_STATUS_AUTHORITY_INVALID, result.cert_status);
        assert_eq!(1, verifier.requests());
        assert_eq!(0, verifier.cache_hits());
        assert_eq!(1, verifier.get_cache_size());

        let (rv, result) = verify_once(&verifier, &params, noop());
        assert_eq!(ERR_CERT_AUTHORITY_INVALID, rv);
        assert_eq!(CERT_STATUS_AUTHORITY_INVALID, result.cert_status);
        assert_eq!(2, verifier.requests());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(1, verifier.get_cache_size());
        assert_eq!(1, state.calls.get());
    }

    #[test]
    fn async_result_is_written_to_the_caller_and_cached_on_completion() {
        let state = Rc::new(InnerState::default());
        state.async_mode.set(true);
        state.rv.set(ERR_CERT_AUTHORITY_INVALID);
        state.result.borrow_mut().cert_status = CERT_STATUS_AUTHORITY_INVALID;
        let verifier = new_verifier(&state, FeatureList::default());
        let params = params("www.example.com");

        let storage: SharedVerifyResult = Rc::new(RefCell::new(CertVerifyResult::default()));
        let completed = Rc::new(Cell::new(None));
        let completed_in_callback = Rc::clone(&completed);
        let mut handle = Rc::clone(&storage);
        let mut request = None;
        let rv = verifier.verify(
            &params,
            &mut handle,
            Box::new(move |error| completed_in_callback.set(Some(error))),
            &mut request,
            &NetLogWithSource::default(),
        );
        assert_eq!(ERR_IO_PENDING, rv);
        assert_eq!(None, completed.get());
        assert_eq!(0, verifier.get_cache_size());

        state.complete_pending();
        assert_eq!(Some(ERR_CERT_AUTHORITY_INVALID), completed.get());
        assert_eq!(CERT_STATUS_AUTHORITY_INVALID, storage.borrow().cert_status);
        assert_eq!(1, verifier.get_cache_size());

        // The next verification is a synchronous cache hit.
        let (rv, result) = verify_once(&verifier, &params, noop());
        assert_eq!(ERR_CERT_AUTHORITY_INVALID, rv);
        assert_eq!(CERT_STATUS_AUTHORITY_INVALID, result.cert_status);
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(1, state.calls.get());
    }

    #[test]
    fn config_change_during_async_verification_is_not_cached() {
        let state = Rc::new(InnerState::default());
        state.async_mode.set(true);
        let verifier = new_verifier(&state, FeatureList::default());
        let params = params("www.example.com");

        let mut handle: SharedVerifyResult = Rc::new(RefCell::new(CertVerifyResult::default()));
        let mut request = None;
        let rv = verifier.verify(
            &params,
            &mut handle,
            noop(),
            &mut request,
            &NetLogWithSource::default(),
        );
        assert_eq!(ERR_IO_PENDING, rv);

        // The configuration changes while the verification is in progress.
        verifier.set_config(&Config::default());
        state.complete_pending();
        assert_eq!(0, verifier.get_cache_size());
    }

    #[test]
    fn disabled_feature_does_not_cache() {
        let state = Rc::new(InnerState::default());
        let mut features = FeatureList::default();
        features.set_enabled(&CACHE_CERT_VERIFICATION, false);
        let verifier = new_verifier(&state, features);
        let params = params("www.example.com");

        verify_once(&verifier, &params, noop());
        verify_once(&verifier, &params, noop());
        assert_eq!(0, verifier.get_cache_size());
        assert_eq!(0, verifier.cache_hits());
        assert_eq!(2, state.calls.get());
    }

    #[test]
    fn cache_entry_expires_when_the_clock_passes_its_ttl() {
        let state = Rc::new(InnerState::default());
        let clock = TestClock::default();
        let verifier = new_verifier_with_clock(&state, &clock);
        let params = params("www.example.com");

        verify_once(&verifier, &params, noop());
        // The default TTL is 1800 seconds.
        clock.advance(TimeDelta::from_secs(1799));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(1, state.calls.get());

        clock.advance(TimeDelta::from_secs(2));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(2, state.calls.get());
    }

    #[test]
    fn cache_entry_ttl_comes_from_the_feature_parameter() {
        // The CacheEntryTtlRespected case: a TTL of 10 seconds.
        let state = Rc::new(InnerState::default());
        let clock = TestClock::default();
        let mut features = FeatureList::default();
        features.set_param(
            &CACHE_CERT_VERIFICATION,
            "CacheCertVerificationTtlSecs",
            "10",
        );
        let verifier = CachingCertVerifier::with_clock(
            Box::new(FakeInner {
                state: Rc::clone(&state),
            }),
            features,
            Histograms::default(),
            Rc::new(clock.clone()),
        );
        let params = params("www.example.com");

        verify_once(&verifier, &params, noop());
        clock.advance(TimeDelta::from_secs(9));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(1, state.calls.get());

        clock.advance(TimeDelta::from_secs(2));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(2, state.calls.get());
    }

    #[test]
    fn cache_entry_max_ttl_is_enforced_through_the_feature_parameter() {
        // The CacheEntryMaxTtlEnforced case: a TTL of 7200 seconds is clamped
        // to 30 minutes.
        let state = Rc::new(InnerState::default());
        let clock = TestClock::default();
        let mut features = FeatureList::default();
        features.set_param(
            &CACHE_CERT_VERIFICATION,
            "CacheCertVerificationTtlSecs",
            "7200",
        );
        let verifier = CachingCertVerifier::with_clock(
            Box::new(FakeInner {
                state: Rc::clone(&state),
            }),
            features,
            Histograms::default(),
            Rc::new(clock.clone()),
        );
        let params = params("www.example.com");

        verify_once(&verifier, &params, noop());
        clock.advance(TimeDelta::from_secs(1799));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());

        clock.advance(TimeDelta::from_secs(2));
        verify_once(&verifier, &params, noop());
        assert_eq!(1, verifier.cache_hits());
        assert_eq!(2, state.calls.get());
    }

    #[test]
    fn different_certificates_do_not_share_a_cache_entry() {
        // The DifferentCACerts case: the key covers the certificate, so a
        // verification with another certificate is not a hit.
        let state = Rc::new(InnerState::default());
        let verifier = new_verifier(&state, FeatureList::default());
        let first = params("www.example.com");
        let other = RequestParams::new(
            &IdentityDigest,
            FakeCert::create(b"other-cert"),
            "www.example.com",
            0,
            &[],
            &[],
        );

        verify_once(&verifier, &first, noop());
        verify_once(&verifier, &other, noop());
        assert_eq!(0, verifier.cache_hits());
        assert_eq!(2, state.calls.get());
        assert_eq!(2, verifier.get_cache_size());
    }

    #[test]
    fn cached_results_default_to_err_failed() {
        let cached = CachedResult::default();
        assert_eq!(ERR_FAILED, cached.error);
    }
}
