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
//! Not ported: `Verify` and `OnRequestFinished`. When the inner verifier
//! completes asynchronously, C++ writes the result into the caller's
//! `CertVerifyResult` and adds it to the cache from the completion callback.
//! The `CertVerifier::verify` trait in `net_cert_s1` gives its callback only the
//! error code, and it does not keep the result storage, so the completed
//! result cannot be read back to cache it. Without those two functions there is
//! no `CertVerifier` implementation for this type, so the methods are inherent.

use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use net_base_s2::net_error_list::ERR_FAILED;
use net_base_s3::features::{CACHE_CERT_VERIFICATION, CACHE_CERT_VERIFICATION_TTL_SECS};
use net_cert_s1::cert_verifier::{
    CertVerifier, Config, Observer, RequestParams, VerifiedCertCallback,
};
use net_cert_s2::cert_database::{self, CertDatabaseObserver};
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s2::expiring_cache::{ExpirationCompare, ExpiringCache};
use net_ssl_s1::x509_certificate::X509Certificate;

/// `kMaxCacheEntries`: the maximum number of entries of the cache.
pub const MAX_CACHE_ENTRIES: usize = 256;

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

/// `net::CachingCertVerifier`, without the `CertVerifier` trait (see the module
/// documentation).
pub struct CachingCertVerifier {
    verifier: Box<dyn CertVerifier<VerifyResult = CertVerifyResult>>,
    state: Arc<Mutex<State>>,
    histograms: Histograms,
    verifier_observer: Arc<dyn Observer>,
    database_observer: Rc<dyn CertDatabaseObserver>,
}

impl CachingCertVerifier {
    /// `CachingCertVerifier(std::unique_ptr<CertVerifier> verifier)`.
    ///
    /// `features` is the feature list that the C++ reads from the global one.
    /// `histograms` receives the metrics. The verifier is registered as an
    /// observer of `verifier` and of the certificate database.
    pub fn new(
        verifier: Box<dyn CertVerifier<VerifyResult = CertVerifyResult>>,
        features: FeatureList,
        histograms: Histograms,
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Weak;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_cert_s1::cert_verifier::Request;

    /// The inner verifier of `ObserverIsForwarded`. It keeps its observers,
    /// as the C++ `MockCertVerifier` does, and it can tell them that the
    /// verifier changed. Its verification is not used by that test.
    struct ObserverOnlyVerifier {
        observers: Arc<Mutex<Vec<Weak<dyn Observer>>>>,
    }

    impl CertVerifier for ObserverOnlyVerifier {
        type VerifyResult = CertVerifyResult;

        fn verify(
            &self,
            _params: &RequestParams,
            _verify_result: &mut CertVerifyResult,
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

    #[test]
    fn cached_results_default_to_err_failed() {
        let cached = CachedResult::default();
        assert_eq!(ERR_FAILED, cached.error);
    }
}
