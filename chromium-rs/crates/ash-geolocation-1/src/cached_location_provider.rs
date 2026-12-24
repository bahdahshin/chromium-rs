// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A location provider that reuses a recent location when it is still valid.
//!
//! Ports `cached_location_provider.h` and `cached_location_provider.cc`.
//!
//! Two caches are kept, one for coarse requests and one for precise requests.
//! They are separate for privacy. A cache entry is reused for one hour
//! (the rate limit). After that, a precise request still reuses it while the
//! eviction strategy says the device has not moved.
//!
//! The field trial phase turns the caches off and only collects metrics, so
//! that the strategies can be compared with the live results.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::cache_eviction_options::{
    CacheEviction, CacheEvictionStrategy, CellularEquivalenceWithTolerance, HasCommonCellTower,
    HasCommonWifiAp, HasCommonWifiApAndCellTower, SimilarityDegree, WifiEquivalenceWithTolerance,
};
use crate::geoposition::Geoposition;
use crate::geoposition_context::GeopositionContext;
use crate::location_fetcher::LocationFetcher;
use crate::location_provider::{LocationProvider, ResponseCallback};
use crate::metrics::{cache_eviction_bucket, histograms};
use crate::network_util::{CellTowerVector, WifiAccessPointVector};

/// The feature that enables the cached provider and sets its parameters.
///
/// The name and default are assumptions about `chromeos_features.h`, which is
/// outside this slice. Check them against that file.
pub const CACHED_LOCATION_PROVIDER: Feature = Feature {
    name: "CachedLocationProvider",
    enabled_by_default: false,
};

const HISTOGRAM_PREFIX: &str = "ChromeOS.Geolocation.CacheEviction";
const FIELD_TRIAL_PHASE_PARAM: &str = "field_trial_phase";
const STRATEGY_PARAM: &str = "strategy";
const TOLERANCE_PARAM: &str = "tolerance";

/// One eviction strategy under test, with its similarity degree if it has one.
pub type EvictionStrategyPair = (Box<dyn CacheEviction>, Option<SimilarityDegree>);

/// Which of the two caches a request uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheSlot {
    Coarse,
    Precise,
}

/// One cached location, with the scans that produced it.
#[derive(Clone, Debug)]
struct GeopositionCache {
    /// The latitude, longitude and accuracy of the position.
    position: Geoposition,
    /// When the position was received from the server. The rate limit is
    /// measured from this time.
    fetch_time: TimeTicks,
    /// The scans that were used. A coarse request has none.
    context: Option<GeopositionContext>,
}

/// The mutable state of the provider. Callbacks hold a weak reference to it.
struct CacheState {
    queue: TaskQueue,
    /// The minimum time between two requests that go to the server.
    rate_limit: Cell<TimeDelta>,
    coarse_location_cache: RefCell<Option<GeopositionCache>>,
    precise_location_cache: RefCell<Option<GeopositionCache>>,
    /// The strategy that decides whether a precise cache entry is still valid.
    eviction_method: Box<dyn CacheEviction>,
    /// The feature parameters, read when they are needed.
    features: FeatureList,
}

impl CacheState {
    fn cache(&self, slot: CacheSlot) -> &RefCell<Option<GeopositionCache>> {
        match slot {
            CacheSlot::Coarse => &self.coarse_location_cache,
            CacheSlot::Precise => &self.precise_location_cache,
        }
    }

    /// True while the field trial collects metrics and the caches are off.
    fn is_field_trial_phase(&self) -> bool {
        self.features
            .param(&CACHED_LOCATION_PROVIDER, FIELD_TRIAL_PHASE_PARAM)
            .and_then(parse_bool)
            .unwrap_or(false)
    }

    /// The position of the cache entry if it can serve this request, and
    /// `None` otherwise. This is `CachedLocationProvider::IsCacheUsable`.
    ///
    /// The entry is usable when it is within the rate limit. Otherwise a
    /// precise request needs `eviction` to say that the device has not moved.
    /// A missing context on either side also means the entry is not usable.
    fn usable_cache_position(
        &self,
        slot: CacheSlot,
        new_context: Option<&GeopositionContext>,
        eviction: Option<&dyn CacheEviction>,
    ) -> Option<Geoposition> {
        if self.is_field_trial_phase() {
            return None;
        }
        let cache = self.cache(slot).borrow();
        let cache = cache.as_ref()?;

        // 1. Within the rate limit, the cache is used whatever the movement.
        if self.queue.now_ticks() - cache.fetch_time <= self.rate_limit.get() {
            return Some(cache.position.clone());
        }

        // 2. Past the rate limit, only precise requests can still use it, and
        // only when the eviction strategy sees no significant displacement.
        let eviction = eviction?;
        let old_context = cache.context.as_ref()?;
        let new_context = new_context?;
        if eviction.is_significant_displacement_indicated(old_context, new_context) {
            None
        } else {
            Some(cache.position.clone())
        }
    }

    /// Runs when the fetcher has a result. A good result replaces the cache
    /// entry of `slot`. The callback always runs.
    fn on_location_resolved(
        &self,
        slot: CacheSlot,
        request_context: Option<GeopositionContext>,
        callback: ResponseCallback,
        position: &Geoposition,
        server_error: bool,
        elapsed: TimeDelta,
    ) {
        if !server_error && position.valid() {
            let new_cache = GeopositionCache {
                position: position.clone(),
                fetch_time: self.queue.now_ticks(),
                context: request_context,
            };
            if self.is_field_trial_phase() {
                let old_cache = self.cache(slot).borrow().clone();
                if let Some(old_cache) = old_cache {
                    self.report_field_trial_metrics(&old_cache, &new_cache);
                }
            }
            *self.cache(slot).borrow_mut() = Some(new_cache);
        }
        callback(position, server_error, elapsed);
    }

    /// For each strategy under test, records whether it predicted a
    /// displacement, and how far the device moved. Coarse entries have no
    /// context, so they record nothing.
    fn report_field_trial_metrics(
        &self,
        old_cache: &GeopositionCache,
        new_cache: &GeopositionCache,
    ) {
        let (Some(old_context), Some(new_context)) = (&old_cache.context, &new_cache.context)
        else {
            return;
        };

        let distance_meters = calculate_distance(
            old_cache.position.latitude,
            old_cache.position.longitude,
            new_cache.position.latitude,
            new_cache.position.longitude,
        );

        for (strategy, similarity_degree) in
            CachedLocationProvider::eviction_strategies_under_test()
        {
            let prediction =
                strategy.is_significant_displacement_indicated(old_context, new_context);
            let Some(name) = histogram_name(strategy.strategy(), similarity_degree, prediction)
            else {
                // The C++ checks these combinations and crashes on a mismatch.
                // The pairs above never mismatch, so this is not reached.
                continue;
            };
            // The C++ converts the distance to an int first.
            let sample = i64::from(distance_meters as i32);
            histograms().record(&name, cache_eviction_bucket(sample));
        }
    }
}

/// Wraps a [`LocationFetcher`] and reuses recent locations when allowed.
pub struct CachedLocationProvider {
    location_fetcher: Rc<LocationFetcher>,
    state: Rc<CacheState>,
}

impl CachedLocationProvider {
    /// Creates the provider. The eviction strategy and the tolerance are read
    /// from `features` now, as in C++. `queue` gives the current time.
    pub fn new(
        location_fetcher: Rc<LocationFetcher>,
        queue: TaskQueue,
        features: &FeatureList,
    ) -> Self {
        let state = CacheState {
            queue,
            rate_limit: Cell::new(TimeDelta::from_hours(1)),
            coarse_location_cache: RefCell::new(None),
            precise_location_cache: RefCell::new(None),
            eviction_method: create_eviction_strategy(features),
            features: features.clone(),
        };
        Self {
            location_fetcher,
            state: Rc::new(state),
        }
    }

    /// The strategies that the field trial measures: each tolerance strategy
    /// at each similarity degree, then the three common-scan strategies.
    ///
    /// The C++ builds this list once. It is built on each call here, since the
    /// strategies hold no state of their own.
    pub fn eviction_strategies_under_test() -> Vec<EvictionStrategyPair> {
        let mut strategies: Vec<EvictionStrategyPair> = Vec::with_capacity(9);
        for degree in [
            SimilarityDegree::Loose,
            SimilarityDegree::Moderate,
            SimilarityDegree::Strict,
        ] {
            strategies.push((
                Box::new(WifiEquivalenceWithTolerance::new(degree)),
                Some(degree),
            ));
            strategies.push((
                Box::new(CellularEquivalenceWithTolerance::new(degree)),
                Some(degree),
            ));
        }
        strategies.push((Box::new(HasCommonWifiAp), None));
        strategies.push((Box::new(HasCommonCellTower), None));
        strategies.push((Box::new(HasCommonWifiApAndCellTower), None));
        strategies
    }

    pub fn rate_limit_for_testing(&self) -> TimeDelta {
        self.state.rate_limit.get()
    }

    pub fn set_rate_limit_for_testing(&self, rate_limit: TimeDelta) {
        self.state.rate_limit.set(rate_limit);
    }

    /// The eviction strategy of this provider.
    pub fn eviction_strategy_for_testing(&self) -> &dyn CacheEviction {
        self.state.eviction_method.as_ref()
    }

    /// The scans that a precise request is based on.
    fn precise_location_context(&self) -> GeopositionContext {
        let mut wifi_context = WifiAccessPointVector::new();
        let mut cell_tower_context = CellTowerVector::new();
        self.location_fetcher
            .get_network_information(&mut wifi_context, &mut cell_tower_context);
        GeopositionContext {
            wifi_context,
            cell_tower_context,
        }
    }
}

impl LocationProvider for CachedLocationProvider {
    fn request_location(
        &self,
        timeout: TimeDelta,
        send_wifi_access_points: bool,
        send_cell_towers: bool,
        callback: ResponseCallback,
    ) {
        // A precise request uses the precise cache and the eviction strategy.
        // A coarse request uses the coarse cache, and never needs a context.
        let is_precise = send_wifi_access_points || send_cell_towers;
        let (slot, context, eviction): (
            CacheSlot,
            Option<GeopositionContext>,
            Option<&dyn CacheEviction>,
        ) = if is_precise {
            (
                CacheSlot::Precise,
                Some(self.precise_location_context()),
                Some(self.state.eviction_method.as_ref()),
            )
        } else {
            (CacheSlot::Coarse, None, None)
        };

        if let Some(position) = self
            .state
            .usable_cache_position(slot, context.as_ref(), eviction)
        {
            callback(&position, false, TimeDelta::ZERO);
            return;
        }

        // Cache miss: ask the server. The result goes to the cache that the
        // request was made for. If the provider is gone, the callback is dropped.
        let state: Weak<CacheState> = Rc::downgrade(&self.state);
        self.location_fetcher.request_geolocation(
            timeout,
            send_wifi_access_points,
            send_cell_towers,
            Box::new(move |position, server_error, elapsed| {
                if let Some(state) = state.upgrade() {
                    state.on_location_resolved(
                        slot,
                        context,
                        callback,
                        position,
                        server_error,
                        elapsed,
                    );
                }
            }),
        );
    }

    fn location_fetcher_for_testing(&self) -> &LocationFetcher {
        &self.location_fetcher
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_strategy(value: &str) -> Option<CacheEvictionStrategy> {
    match value {
        "wifi_tolerance" => Some(CacheEvictionStrategy::WifiTolerance),
        "common_wifi" => Some(CacheEvictionStrategy::CommonWifi),
        "cellular_tolerance" => Some(CacheEvictionStrategy::CellularTolerance),
        "common_cell" => Some(CacheEvictionStrategy::CommonCell),
        "common_wifi_and_cell" => Some(CacheEvictionStrategy::CommonWifiAndCell),
        _ => None,
    }
}

fn parse_similarity_degree(value: &str) -> Option<SimilarityDegree> {
    match value {
        "loose_similarity" => Some(SimilarityDegree::Loose),
        "moderate_similarity" => Some(SimilarityDegree::Moderate),
        "strict_similarity" => Some(SimilarityDegree::Strict),
        _ => None,
    }
}

/// Builds the strategy from the feature parameters. An unknown or missing
/// value gives the default, as `base::FeatureParam` does.
fn create_eviction_strategy(features: &FeatureList) -> Box<dyn CacheEviction> {
    let tolerance = features
        .param(&CACHED_LOCATION_PROVIDER, TOLERANCE_PARAM)
        .and_then(parse_similarity_degree)
        .unwrap_or(SimilarityDegree::Moderate);
    let strategy = features
        .param(&CACHED_LOCATION_PROVIDER, STRATEGY_PARAM)
        .and_then(parse_strategy)
        .unwrap_or(CacheEvictionStrategy::WifiTolerance);

    match strategy {
        CacheEvictionStrategy::CommonWifi => Box::new(HasCommonWifiAp),
        CacheEvictionStrategy::CellularTolerance => {
            Box::new(CellularEquivalenceWithTolerance::new(tolerance))
        }
        CacheEvictionStrategy::CommonCell => Box::new(HasCommonCellTower),
        CacheEvictionStrategy::CommonWifiAndCell => Box::new(HasCommonWifiApAndCellTower),
        CacheEvictionStrategy::WifiTolerance => {
            Box::new(WifiEquivalenceWithTolerance::new(tolerance))
        }
    }
}

fn strategy_name(strategy: CacheEvictionStrategy) -> &'static str {
    match strategy {
        CacheEvictionStrategy::WifiTolerance => "WifiTolerance",
        CacheEvictionStrategy::CommonWifi => "CommonWifi",
        CacheEvictionStrategy::CellularTolerance => "CellularTolerance",
        CacheEvictionStrategy::CommonCell => "CommonCell",
        CacheEvictionStrategy::CommonWifiAndCell => "CommonWifiAndCell",
    }
}

fn similarity_degree_name(similarity_degree: SimilarityDegree) -> &'static str {
    match similarity_degree {
        SimilarityDegree::Loose => "Loose",
        SimilarityDegree::Moderate => "Moderate",
        SimilarityDegree::Strict => "Strict",
    }
}

/// The name of the histogram for one strategy and prediction.
///
/// The tolerance strategies need a similarity degree, and the common-scan
/// strategies must not have one. Any other pair gives `None`.
fn histogram_name(
    strategy: CacheEvictionStrategy,
    similarity_degree: Option<SimilarityDegree>,
    prediction: bool,
) -> Option<String> {
    let degree_is_valid = match strategy {
        CacheEvictionStrategy::WifiTolerance | CacheEvictionStrategy::CellularTolerance => {
            similarity_degree.is_some()
        }
        CacheEvictionStrategy::CommonWifi
        | CacheEvictionStrategy::CommonCell
        | CacheEvictionStrategy::CommonWifiAndCell => similarity_degree.is_none(),
    };
    if !degree_is_valid {
        return None;
    }
    let degree = similarity_degree.map(similarity_degree_name).unwrap_or("");
    let prediction_token = if prediction {
        "PredictedYes"
    } else {
        "PredictedNo"
    };
    Some(format!(
        "{HISTOGRAM_PREFIX}.{}{degree}.{prediction_token}",
        strategy_name(strategy)
    ))
}

/// The distance in meters between two positions, along a great circle.
fn calculate_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_METERS: f64 = 6_371_000.0;

    let to_radians = |degrees: f64| degrees * std::f64::consts::PI / 180.0;
    let lat1_rad = to_radians(lat1);
    let lat2_rad = to_radians(lat2);
    let delta_lat_rad = to_radians(lat2 - lat1);
    let delta_lon_rad = to_radians(lon2 - lon1);

    // hav(theta) = hav(delta_lat) + cos(lat1)*cos(lat2)*hav(delta_lon)
    let mut hav_theta = (delta_lat_rad / 2.0).sin() * (delta_lat_rad / 2.0).sin()
        + lat1_rad.cos()
            * lat2_rad.cos()
            * (delta_lon_rad / 2.0).sin()
            * (delta_lon_rad / 2.0).sin();

    // Clamp to [0, 1]. Rounding can otherwise push it outside and give NaN.
    hav_theta = hav_theta.clamp(0.0, 1.0);

    let theta = 2.0 * hav_theta.sqrt().asin();
    EARTH_RADIUS_METERS * theta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_zero_for_same_point() {
        assert_eq!(0.0, calculate_distance(10.0, 10.0, 10.0, 10.0));
    }

    #[test]
    fn histogram_names_follow_the_pairs() {
        assert_eq!(
            Some("ChromeOS.Geolocation.CacheEviction.WifiToleranceLoose.PredictedNo".to_owned()),
            histogram_name(
                CacheEvictionStrategy::WifiTolerance,
                Some(SimilarityDegree::Loose),
                false
            )
        );
        assert_eq!(
            Some("ChromeOS.Geolocation.CacheEviction.CommonCell.PredictedYes".to_owned()),
            histogram_name(CacheEvictionStrategy::CommonCell, None, true)
        );
        assert_eq!(
            None,
            histogram_name(
                CacheEvictionStrategy::CommonCell,
                Some(SimilarityDegree::Strict),
                true
            )
        );
        assert_eq!(
            None,
            histogram_name(CacheEvictionStrategy::CellularTolerance, None, true)
        );
    }

    #[test]
    fn under_test_list_has_nine_strategies() {
        let strategies = CachedLocationProvider::eviction_strategies_under_test();
        assert_eq!(9, strategies.len());
        assert_eq!(None, strategies.last().and_then(|(_, degree)| *degree));
    }

    #[test]
    fn parameters_parse_only_known_values() {
        assert_eq!(Some(true), parse_bool("true"));
        assert_eq!(None, parse_bool("yes"));
        assert_eq!(
            Some(CacheEvictionStrategy::CommonWifiAndCell),
            parse_strategy("common_wifi_and_cell")
        );
        assert_eq!(None, parse_strategy("WifiTolerance"));
        assert_eq!(
            Some(SimilarityDegree::Strict),
            parse_similarity_degree("strict_similarity")
        );
    }

    use crate::geolocation_handler::GeolocationHandler;
    use crate::geoposition::Status;
    use crate::location_fetcher::HttpTransport;
    use crate::metrics::histograms;
    use crate::network_util::{CellTowerVector, WifiAccessPointVector};
    use crate::simple_geolocation_request::SimpleGeolocationRequest;
    use crate::test_utils::{
        run_until_done, test_cell_tower, test_wifi_ap, FakeNetworkDelegate, FakeTransport,
        GeolocationApiInterceptor, Receiver, TEST_GEOLOCATION_PROVIDER_URL,
    };

    const REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_millis(100);

    /// The provider over fakes, with one Wi-Fi access point and one cell tower
    /// on the device.
    struct Fixture {
        queue: TaskQueue,
        interceptor: Rc<RefCell<GeolocationApiInterceptor>>,
        network: Rc<FakeNetworkDelegate>,
        transport: Rc<dyn HttpTransport>,
        provider: CachedLocationProvider,
        use_wifi: bool,
        use_cell: bool,
    }

    impl Fixture {
        fn new(use_wifi: bool, use_cell: bool, features: &FeatureList) -> Self {
            let queue = TaskQueue::default();
            let interceptor = Rc::new(RefCell::new(GeolocationApiInterceptor::default()));
            let network = Rc::new(FakeNetworkDelegate::default());
            network.add_wifi_ap(test_wifi_ap());
            network.add_cell_tower(test_cell_tower());
            let transport: Rc<dyn HttpTransport> =
                Rc::new(FakeTransport::new(interceptor.clone(), queue.clone()));
            let fetcher = LocationFetcher::new(
                transport.clone(),
                queue.clone(),
                TEST_GEOLOCATION_PROVIDER_URL,
                None,
                network.clone(),
            );
            let provider = CachedLocationProvider::new(fetcher, queue.clone(), features);
            Self {
                queue,
                interceptor,
                network,
                transport,
                provider,
                use_wifi,
                use_cell,
            }
        }

        fn attempts(&self) -> usize {
            self.interceptor.borrow().attempts()
        }

        /// The body that a request with these scans sends. Empty scans are
        /// dropped, as the fetcher does.
        fn request_body_for(
            &self,
            wifi: Option<WifiAccessPointVector>,
            cells: Option<CellTowerVector>,
        ) -> String {
            let wifi = wifi.filter(|aps| !aps.is_empty());
            let cells = cells.filter(|towers| !towers.is_empty());
            SimpleGeolocationRequest::new(
                self.transport.clone(),
                self.queue.clone(),
                TEST_GEOLOCATION_PROVIDER_URL,
                None,
                TimeDelta::ZERO,
                wifi,
                cells,
            )
            .format_request_body_for_testing()
        }

        /// Makes the server answer `position` to the current request body.
        fn configure_location_response(&self, position: Geoposition) {
            let mut wifi = WifiAccessPointVector::new();
            let mut cells = CellTowerVector::new();
            self.network.get_network_information(&mut wifi, &mut cells);
            let wifi = self.use_wifi.then_some(wifi);
            let cells = self.use_cell.then_some(cells);
            let body = self.request_body_for(wifi, cells);
            self.interceptor
                .borrow_mut()
                .register_response_for_query(body, position);
        }

        fn request(&self, timeout: TimeDelta, use_wifi: bool, use_cell: bool) -> Receiver {
            let receiver = Receiver::default();
            self.provider
                .request_location(timeout, use_wifi, use_cell, receiver.callback());
            run_until_done(&self.queue, &receiver);
            receiver
        }

        /// The same request as the fixture's own scans, as the tests use.
        fn request_own(&self) -> Receiver {
            self.request(REQUEST_TIMEOUT, self.use_wifi, self.use_cell)
        }
    }

    fn default_features() -> FeatureList {
        FeatureList::default()
    }

    /// The feature list of the field trial tests. The feature is enabled, and
    /// the parameters are the given values.
    fn field_trial_features(
        field_trial_phase: bool,
        strategy: &str,
        tolerance: &str,
    ) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&CACHED_LOCATION_PROVIDER, true);
        features.set_param(
            &CACHED_LOCATION_PROVIDER,
            FIELD_TRIAL_PHASE_PARAM,
            if field_trial_phase { "true" } else { "false" },
        );
        features.set_param(&CACHED_LOCATION_PROVIDER, STRATEGY_PARAM, strategy);
        features.set_param(&CACHED_LOCATION_PROVIDER, TOLERANCE_PARAM, tolerance);
        features
    }

    /// The names of the field trial histograms, each with its prediction suffix.
    fn field_trial_histogram_names(prediction: &str) -> Vec<String> {
        CachedLocationProvider::eviction_strategies_under_test()
            .iter()
            .map(|(strategy, degree)| {
                let degree = degree.map(similarity_degree_name).unwrap_or("");
                format!(
                    "{HISTOGRAM_PREFIX}.{}{degree}.{prediction}",
                    strategy_name(strategy.strategy())
                )
            })
            .collect()
    }

    fn same_position(a: &Geoposition, b: &Geoposition) -> bool {
        a.latitude == b.latitude && a.longitude == b.longitude && a.accuracy == b.accuracy
    }

    /// The four combinations of scan flags.
    const SCAN_FLAGS: [(bool, bool); 4] =
        [(false, false), (false, true), (true, false), (true, true)];

    #[test]
    fn first_request_fetches_location() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            let fixture = Fixture::new(use_wifi, use_cell, &default_features());
            let receiver = fixture.request_own();
            assert!(receiver.is_done());
            assert_eq!(1, fixture.attempts());
        }
    }

    #[test]
    fn sequential_request_returns_cache() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            let fixture = Fixture::new(use_wifi, use_cell, &default_features());
            let first = fixture.request_own();
            assert_eq!(1, fixture.attempts());

            let second = fixture.request_own();
            // No new call was made, and the position is the same.
            assert_eq!(1, fixture.attempts());
            assert_eq!(first.position(), second.position());
        }
    }

    #[test]
    fn coarse_and_precise_caches_are_separate() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            let fixture = Fixture::new(use_wifi, use_cell, &default_features());
            let first = fixture.request_own();
            assert_eq!(1, fixture.attempts());

            // The opposite granularity: precise if the fixture is coarse, and
            // the reverse.
            let precise = use_wifi || use_cell;
            let (opposite_wifi, opposite_cell) = if precise {
                (false, false)
            } else {
                (true, true)
            };
            // Real time passes between the two answers, so their timestamps differ.
            fixture.queue.fast_forward_by(TimeDelta::from_millis(1));
            let second = fixture.request(REQUEST_TIMEOUT, opposite_wifi, opposite_cell);
            assert_eq!(2, fixture.attempts());
            assert_ne!(first.position(), second.position());

            // Each granularity now returns its own cached value.
            let again_first = fixture.request_own();
            assert_eq!(2, fixture.attempts());
            assert_eq!(first.position(), again_first.position());

            let again_second = fixture.request(REQUEST_TIMEOUT, opposite_wifi, opposite_cell);
            assert_eq!(2, fixture.attempts());
            assert_eq!(second.position(), again_second.position());
        }
    }

    #[test]
    fn field_trial_metrics_same_location() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            crate::metrics::reset_histograms_for_testing();
            let features = field_trial_features(true, "wifi_tolerance", "loose_similarity");
            let fixture = Fixture::new(use_wifi, use_cell, &features);
            let precise = use_wifi || use_cell;
            let no_names = field_trial_histogram_names("PredictedNo");
            let yes_names = field_trial_histogram_names("PredictedYes");

            let first = fixture.request_own();
            assert_eq!(1, fixture.attempts());
            // The first fetch fills no histogram, since the cache is empty.
            for name in no_names.iter().chain(&yes_names) {
                assert_eq!(0, histograms().total(name));
            }

            let second = fixture.request_own();
            assert_eq!(2, fixture.attempts());
            assert!(same_position(&first.position(), &second.position()));

            if !precise {
                // Coarse requests do not fill the eviction histograms.
                for name in no_names.iter().chain(&yes_names) {
                    assert_eq!(0, histograms().total(name));
                }
            } else {
                for name in &no_names {
                    assert_eq!(1, histograms().total(name));
                    assert_eq!(1, histograms().count(name, 0));
                }
                for name in &yes_names {
                    assert_eq!(0, histograms().total(name));
                }
            }
        }
    }

    #[test]
    fn field_trial_metrics_different_location() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            crate::metrics::reset_histograms_for_testing();
            let features = field_trial_features(true, "wifi_tolerance", "loose_similarity");
            let fixture = Fixture::new(use_wifi, use_cell, &features);
            let precise = use_wifi || use_cell;
            let no_names = field_trial_histogram_names("PredictedNo");
            let yes_names = field_trial_histogram_names("PredictedYes");

            // The server answers this location.
            let mut expected = Geoposition {
                latitude: 10.0,
                longitude: 10.0,
                accuracy: 100.0,
                status: Status::Ok,
                timestamp: fixture.queue.now(),
                ..Geoposition::default()
            };
            fixture.configure_location_response(expected.clone());
            let first = fixture.request_own();
            assert_eq!(1, fixture.attempts());
            assert!(first.is_done());
            for name in no_names.iter().chain(&yes_names) {
                assert_eq!(0, histograms().total(name));
            }

            // Then the diametrically opposite location.
            expected.latitude *= -1.0;
            expected.longitude *= -1.0;
            fixture.configure_location_response(expected.clone());
            let second = fixture.request_own();
            assert_eq!(2, fixture.attempts());
            assert_eq!(expected.latitude, second.position().latitude);
            assert_eq!(expected.longitude, second.position().longitude);

            if !precise {
                for name in no_names.iter().chain(&yes_names) {
                    assert_eq!(0, histograms().total(name));
                }
            } else {
                // About 3,100 km apart, so the distance is in the top bucket.
                for name in &no_names {
                    assert_eq!(1, histograms().total(name));
                    assert_eq!(1, histograms().count(name, 1_000_000));
                }
                for name in &yes_names {
                    assert_eq!(0, histograms().total(name));
                }
            }

            // Empty the scans, so every strategy predicts a displacement.
            fixture.network.remove_wifi_ap(&test_wifi_ap());
            fixture.network.remove_cell_tower(&test_cell_tower());
            let _third = fixture.request_own();
            assert_eq!(3, fixture.attempts());

            if !precise {
                for name in no_names.iter().chain(&yes_names) {
                    assert_eq!(0, histograms().total(name));
                }
            } else {
                for name in &no_names {
                    assert_eq!(1, histograms().total(name));
                    assert_eq!(1, histograms().count(name, 1_000_000));
                }
                for name in &yes_names {
                    assert_eq!(1, histograms().total(name));
                    assert_eq!(1, histograms().count(name, 1_000_000));
                }
            }
        }
    }

    #[test]
    fn field_trial_optimizations_are_disabled() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            crate::metrics::reset_histograms_for_testing();
            let features = field_trial_features(true, "wifi_tolerance", "loose_similarity");
            let fixture = Fixture::new(use_wifi, use_cell, &features);
            let first = fixture.request_own().position();
            assert_eq!(1, fixture.attempts());

            // The second request still goes to the server. Only the timestamp may differ.
            let second = fixture.request_own().position();
            assert_eq!(2, fixture.attempts());
            assert_eq!(first.latitude, second.latitude);
            assert_eq!(first.longitude, second.longitude);
            assert_eq!(first.accuracy, second.accuracy);
            assert_eq!(first.status, second.status);
            assert_eq!(first.error_code, second.error_code);
        }
    }

    #[test]
    fn field_trial_disabled_uses_the_configured_strategy() {
        let strategies = [
            ("wifi_tolerance", CacheEvictionStrategy::WifiTolerance),
            ("common_wifi", CacheEvictionStrategy::CommonWifi),
            (
                "cellular_tolerance",
                CacheEvictionStrategy::CellularTolerance,
            ),
            ("common_cell", CacheEvictionStrategy::CommonCell),
            (
                "common_wifi_and_cell",
                CacheEvictionStrategy::CommonWifiAndCell,
            ),
        ];
        for (param, expected) in strategies {
            let features = field_trial_features(false, param, "loose_similarity");
            let fixture = Fixture::new(true, true, &features);
            assert_eq!(
                expected,
                fixture.provider.eviction_strategy_for_testing().strategy()
            );
        }
    }

    #[test]
    fn check_rate_limit() {
        for (use_wifi, use_cell) in SCAN_FLAGS {
            let fixture = Fixture::new(use_wifi, use_cell, &default_features());
            let queue = fixture.queue.clone();

            // The first request always fetches.
            let first_receiver = Receiver::default();
            fixture.provider.request_location(
                REQUEST_TIMEOUT,
                use_wifi,
                use_cell,
                first_receiver.callback(),
            );
            queue.fast_forward_by(REQUEST_TIMEOUT);
            let first = first_receiver.position();
            assert_eq!(1, fixture.attempts());

            // At the end of the rate limit, the cache is still used.
            queue.fast_forward_by(fixture.provider.rate_limit_for_testing() - REQUEST_TIMEOUT);
            let second_receiver = Receiver::default();
            fixture.provider.request_location(
                REQUEST_TIMEOUT,
                use_wifi,
                use_cell,
                second_receiver.callback(),
            );
            queue.fast_forward_by(REQUEST_TIMEOUT);
            assert_eq!(1, fixture.attempts());
            assert_eq!(first, second_receiver.position());

            // Past the rate limit. Clear the scans, so the eviction sees a move.
            queue.fast_forward_by(TimeDelta::from_millis(1));
            if use_wifi || use_cell {
                fixture.network.remove_wifi_ap(&test_wifi_ap());
                fixture.network.remove_cell_tower(&test_cell_tower());
            }

            // The server answers a different location.
            let new_expected = Geoposition {
                latitude: 10.0,
                longitude: 10.0,
                accuracy: 100.0,
                status: Status::Ok,
                timestamp: queue.now(),
                ..Geoposition::default()
            };
            fixture.configure_location_response(new_expected.clone());

            let third_receiver = Receiver::default();
            fixture.provider.request_location(
                REQUEST_TIMEOUT,
                use_wifi,
                use_cell,
                third_receiver.callback(),
            );
            queue.fast_forward_by(REQUEST_TIMEOUT);
            assert_eq!(2, fixture.attempts());
            assert_eq!(new_expected, third_receiver.position());
        }
    }

    #[test]
    fn provider_is_dropped_before_its_response() {
        // The callback of a dropped provider never runs, as with a WeakPtr.
        let receiver = {
            let fixture = Fixture::new(false, false, &default_features());
            let receiver = Receiver::default();
            fixture
                .provider
                .request_location(REQUEST_TIMEOUT, false, false, receiver.callback());
            receiver
        };
        assert!(!receiver.is_done());
    }
}
