// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Cache eviction strategies: decide whether two scans show that the device
//! has moved far enough to invalidate a cached location.
//!
//! Ports `cache_eviction_options.h` and `cache_eviction_options.cc`.

use crate::geoposition_context::GeopositionContext;
use crate::network_util::{CellTower, WifiAccessPoint};

/// The eviction strategies that can be selected by the field trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheEvictionStrategy {
    /// Compares Wi-Fi access points with a similarity tolerance.
    WifiTolerance,
    /// Evicts when no Wi-Fi access point is common to both scans.
    CommonWifi,
    /// Compares cell towers with a similarity tolerance.
    CellularTolerance,
    /// Evicts when no cell tower is common to both scans.
    CommonCell,
    /// Evicts when neither Wi-Fi nor cell towers are common.
    CommonWifiAndCell,
}

/// How much overlap two scans need to be treated as the same place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimilarityDegree {
    /// 50% overlap is required.
    Loose,
    /// 70% overlap is required.
    Moderate,
    /// 90% overlap is required.
    Strict,
}

impl SimilarityDegree {
    /// The required overlap ratio, from 0.0 to 1.0. A higher degree requires a
    /// larger overlap to keep the cache valid, so the cache expires more easily.
    fn similarity_threshold(self) -> f64 {
        match self {
            Self::Loose => 0.5,
            Self::Moderate => 0.7,
            Self::Strict => 0.9,
        }
    }
}

/// One eviction strategy.
pub trait CacheEviction {
    /// The strategy that this object implements.
    fn strategy(&self) -> CacheEvictionStrategy;

    /// Returns true if the difference between the two scans implies a
    /// significant physical displacement. That triggers a cache eviction.
    ///
    /// What "significant" means is up to each implementation. All of them
    /// must give a policy that suits the ChromeOS system services.
    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool;
}

/// Counts the items of `a` that also occur in `b`, comparing by `key`.
///
/// This is the size of the `std::set_intersection` of the two scans after
/// each is stably sorted by key. Equal keys pair up one to one, so a key that
/// occurs twice in both lists counts twice, and once in only one of them.
fn common_count<T, K: Ord>(a: &[T], b: &[T], key: impl Fn(&T) -> &K) -> usize {
    let mut sorted_a: Vec<&T> = a.iter().collect();
    let mut sorted_b: Vec<&T> = b.iter().collect();
    sorted_a.sort_by(|x, y| key(x).cmp(key(y)));
    sorted_b.sort_by(|x, y| key(x).cmp(key(y)));

    let (mut i, mut j, mut common) = (0, 0, 0);
    while let (Some(x), Some(y)) = (sorted_a.get(i), sorted_b.get(j)) {
        match key(x).cmp(key(y)) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
    }
    common
}

/// True if `common` is below the required share of the larger scan.
fn is_below_tolerance(
    common: usize,
    len_a: usize,
    len_b: usize,
    similarity_degree: SimilarityDegree,
) -> bool {
    // The C++ converts the sizes to double before multiplying, so this does too.
    (common as f64) < (len_a.max(len_b) as f64) * similarity_degree.similarity_threshold()
}

/// Wi-Fi scans are similar enough when enough access points are shared.
#[derive(Clone, Copy, Debug)]
pub struct WifiEquivalenceWithTolerance {
    similarity_degree: SimilarityDegree,
}

impl WifiEquivalenceWithTolerance {
    pub fn new(similarity_degree: SimilarityDegree) -> Self {
        Self { similarity_degree }
    }
}

impl CacheEviction for WifiEquivalenceWithTolerance {
    fn strategy(&self) -> CacheEvictionStrategy {
        CacheEvictionStrategy::WifiTolerance
    }

    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool {
        let (scan_a, scan_b) = (&context_a.wifi_context, &context_b.wifi_context);
        if scan_a.is_empty() && scan_b.is_empty() {
            return false;
        }
        let common = common_count(scan_a, scan_b, |ap: &WifiAccessPoint| &ap.mac_address);
        is_below_tolerance(common, scan_a.len(), scan_b.len(), self.similarity_degree)
    }
}

/// Wi-Fi scans differ when they share no access point.
#[derive(Clone, Copy, Debug, Default)]
pub struct HasCommonWifiAp;

impl CacheEviction for HasCommonWifiAp {
    fn strategy(&self) -> CacheEvictionStrategy {
        CacheEvictionStrategy::CommonWifi
    }

    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool {
        let (scan_a, scan_b) = (&context_a.wifi_context, &context_b.wifi_context);
        if scan_a.is_empty() && scan_b.is_empty() {
            return false;
        }
        common_count(scan_a, scan_b, |ap: &WifiAccessPoint| &ap.mac_address) == 0
    }
}

/// Cell scans are similar enough when enough cell towers are shared.
#[derive(Clone, Copy, Debug)]
pub struct CellularEquivalenceWithTolerance {
    similarity_degree: SimilarityDegree,
}

impl CellularEquivalenceWithTolerance {
    pub fn new(similarity_degree: SimilarityDegree) -> Self {
        Self { similarity_degree }
    }
}

impl CacheEviction for CellularEquivalenceWithTolerance {
    fn strategy(&self) -> CacheEvictionStrategy {
        CacheEvictionStrategy::CellularTolerance
    }

    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool {
        let (scan_a, scan_b) = (&context_a.cell_tower_context, &context_b.cell_tower_context);
        if scan_a.is_empty() && scan_b.is_empty() {
            return false;
        }
        let common = common_count(scan_a, scan_b, |cell: &CellTower| &cell.ci);
        is_below_tolerance(common, scan_a.len(), scan_b.len(), self.similarity_degree)
    }
}

/// Cell scans differ when they share no cell tower.
#[derive(Clone, Copy, Debug, Default)]
pub struct HasCommonCellTower;

impl CacheEviction for HasCommonCellTower {
    fn strategy(&self) -> CacheEvictionStrategy {
        CacheEvictionStrategy::CommonCell
    }

    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool {
        let (scan_a, scan_b) = (&context_a.cell_tower_context, &context_b.cell_tower_context);
        if scan_a.is_empty() && scan_b.is_empty() {
            return false;
        }
        common_count(scan_a, scan_b, |cell: &CellTower| &cell.ci) == 0
    }
}

/// Displacement is indicated when either Wi-Fi or cell scans differ.
#[derive(Clone, Copy, Debug, Default)]
pub struct HasCommonWifiApAndCellTower;

impl CacheEviction for HasCommonWifiApAndCellTower {
    fn strategy(&self) -> CacheEvictionStrategy {
        CacheEvictionStrategy::CommonWifiAndCell
    }

    fn is_significant_displacement_indicated(
        &self,
        context_a: &GeopositionContext,
        context_b: &GeopositionContext,
    ) -> bool {
        HasCommonWifiAp.is_significant_displacement_indicated(context_a, context_b)
            || HasCommonCellTower.is_significant_displacement_indicated(context_a, context_b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_util::{CellTower, WifiAccessPoint};
    use chromium_base::time::Time;

    const NUM_SCANS: usize = 20;
    const DEGREES: [SimilarityDegree; 3] = [
        SimilarityDegree::Loose,
        SimilarityDegree::Moderate,
        SimilarityDegree::Strict,
    ];

    fn test_wifi_ap(i: usize) -> WifiAccessPoint {
        WifiAccessPoint {
            ssid: "ssid".to_owned(),
            mac_address: format!("00:00:00:00:00:00:{i}"),
            timestamp: Time::default(),
            signal_strength: 0,
            signal_to_noise: 0,
            channel: 0,
        }
    }

    fn test_cell_tower(i: usize) -> CellTower {
        CellTower {
            mcc: "0".to_owned(),
            mnc: "0".to_owned(),
            lac: "0".to_owned(),
            ci: i.to_string(),
            timestamp: Time::default(),
        }
    }

    fn populate_wifi_aps(
        context: &mut GeopositionContext,
        n: usize,
        shuffle_ssid: bool,
        shuffle_signal: bool,
    ) {
        for i in 0..n {
            let mut ap = test_wifi_ap(0);
            ap.mac_address.push_str(&format!(":{i}"));
            if shuffle_ssid {
                ap.ssid.push_str(&format!("_{i}"));
            }
            if shuffle_signal {
                ap.signal_strength = i as i32;
            }
            context.wifi_context.push(ap);
        }
    }

    fn populate_cell_towers(context: &mut GeopositionContext, n: usize, shuffle_lac: bool) {
        for i in 0..n {
            let mut cell = test_cell_tower(0);
            cell.ci = i.to_string();
            if shuffle_lac {
                cell.lac = i.to_string();
            }
            context.cell_tower_context.push(cell);
        }
    }

    fn threshold(degree: SimilarityDegree) -> f64 {
        degree.similarity_threshold()
    }

    /// Checks the empty-scan rules for one strategy, as the C++ `CheckEmpty`
    /// tests do.
    fn check_empty(strategy: &dyn CacheEviction) {
        let mut old_context = GeopositionContext::default();
        // Two empty contexts never flag displacement.
        assert!(!strategy.is_significant_displacement_indicated(&old_context, &old_context));

        old_context.wifi_context.push(test_wifi_ap(0));
        old_context.cell_tower_context.push(test_cell_tower(0));
        assert!(!strategy.is_significant_displacement_indicated(&old_context, &old_context));

        // If only one context is empty, displacement is implied, both ways.
        let new_context = GeopositionContext::default();
        assert!(strategy.is_significant_displacement_indicated(&old_context, &new_context));
        assert!(strategy.is_significant_displacement_indicated(&new_context, &old_context));
    }

    #[test]
    fn wifi_equivalence_check_empty() {
        for degree in DEGREES {
            check_empty(&WifiEquivalenceWithTolerance::new(degree));
        }
    }

    #[test]
    fn wifi_equivalence_check_tolerance_limits() {
        for degree in DEGREES {
            for shuffle_ssid in [false, true] {
                for shuffle_signal in [false, true] {
                    let eviction = WifiEquivalenceWithTolerance::new(degree);
                    let mut old_context = GeopositionContext::default();
                    let mut new_context = GeopositionContext::default();

                    populate_wifi_aps(&mut old_context, NUM_SCANS, shuffle_ssid, shuffle_signal);
                    // The new scan is the first `kNumScans * tolerance` items,
                    // to test the boundary.
                    let kept = (NUM_SCANS as f64 * threshold(degree)) as usize;
                    populate_wifi_aps(&mut new_context, kept, shuffle_ssid, shuffle_signal);

                    assert!(
                        !eviction.is_significant_displacement_indicated(&old_context, &new_context)
                    );
                    assert!(
                        !eviction.is_significant_displacement_indicated(&new_context, &old_context)
                    );

                    // Dropping one more access point goes below the threshold.
                    new_context.wifi_context.pop();
                    assert!(
                        eviction.is_significant_displacement_indicated(&old_context, &new_context)
                    );
                    assert!(
                        eviction.is_significant_displacement_indicated(&new_context, &old_context)
                    );
                }
            }
        }
    }

    #[test]
    fn has_common_wifi_ap_check_empty() {
        let eviction = HasCommonWifiAp;
        let mut old_context = GeopositionContext::default();
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        // Identical contexts do not flag displacement.
        old_context.wifi_context.push(test_wifi_ap(0));
        old_context.cell_tower_context.push(test_cell_tower(0));
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        let new_context = GeopositionContext::default();
        assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
        assert!(eviction.is_significant_displacement_indicated(&new_context, &old_context));
    }

    #[test]
    fn has_common_wifi_ap_only_mac_addresses_matter() {
        let eviction = HasCommonWifiAp;
        let wifi_ap_0 = WifiAccessPoint {
            ssid: "ssid_0".to_owned(),
            mac_address: "00:00:00:00:00:00".to_owned(),
            timestamp: Time::default(),
            signal_strength: 0,
            signal_to_noise: 0,
            channel: 0,
        };
        let wifi_ap_1 = WifiAccessPoint {
            ssid: "ssid_1".to_owned(),
            mac_address: "00:00:00:00:00:00".to_owned(),
            timestamp: Time::default(),
            signal_strength: 1,
            signal_to_noise: 1,
            channel: 1,
        };
        let mut old_context = GeopositionContext::default();
        let mut new_context = GeopositionContext::default();

        old_context.wifi_context.push(wifi_ap_0.clone());
        new_context.wifi_context.push(wifi_ap_1);
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &new_context));

        let mut wifi_ap_2 = wifi_ap_0;
        wifi_ap_2.mac_address = "00:00:00:00:00:01".to_owned();
        new_context.wifi_context.clear();
        new_context.wifi_context.push(wifi_ap_2);
        assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
    }

    #[test]
    fn cellular_equivalence_check_empty() {
        for degree in DEGREES {
            check_empty(&CellularEquivalenceWithTolerance::new(degree));
        }
    }

    #[test]
    fn cellular_equivalence_check_tolerance_limits() {
        for degree in DEGREES {
            for shuffle_lac in [false, true] {
                let eviction = CellularEquivalenceWithTolerance::new(degree);
                let mut old_context = GeopositionContext::default();
                let mut new_context = GeopositionContext::default();

                populate_cell_towers(&mut old_context, NUM_SCANS, shuffle_lac);
                let kept = (NUM_SCANS as f64 * threshold(degree)) as usize;
                populate_cell_towers(&mut new_context, kept, shuffle_lac);

                assert!(!eviction.is_significant_displacement_indicated(&old_context, &new_context));
                assert!(!eviction.is_significant_displacement_indicated(&new_context, &old_context));

                new_context.cell_tower_context.pop();
                assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
                assert!(eviction.is_significant_displacement_indicated(&new_context, &old_context));
            }
        }
    }

    #[test]
    fn has_common_cell_tower_check_empty() {
        let eviction = HasCommonCellTower;
        let mut old_context = GeopositionContext::default();
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        old_context.wifi_context.push(test_wifi_ap(0));
        old_context.cell_tower_context.push(test_cell_tower(0));
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        let new_context = GeopositionContext::default();
        assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
        assert!(eviction.is_significant_displacement_indicated(&new_context, &old_context));
    }

    #[test]
    fn has_common_cell_tower_only_cell_id_matters() {
        let eviction = HasCommonCellTower;
        let cell_tower_0 = CellTower {
            mcc: "0".to_owned(),
            mnc: "0".to_owned(),
            lac: "0".to_owned(),
            ci: "0".to_owned(),
            timestamp: Time::default(),
        };
        let cell_tower_1 = CellTower {
            mcc: "1".to_owned(),
            mnc: "1".to_owned(),
            lac: "1".to_owned(),
            ci: "0".to_owned(),
            timestamp: Time::default(),
        };
        let mut old_context = GeopositionContext::default();
        let mut new_context = GeopositionContext::default();

        old_context.cell_tower_context.push(cell_tower_0.clone());
        new_context.cell_tower_context.push(cell_tower_1);
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &new_context));

        let mut cell_tower_2 = cell_tower_0;
        cell_tower_2.ci = "1".to_owned();
        new_context.cell_tower_context.clear();
        new_context.cell_tower_context.push(cell_tower_2);
        assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
    }

    #[test]
    fn has_common_wifi_ap_and_cell_tower_check_empty() {
        let eviction = HasCommonWifiApAndCellTower;
        let mut old_context = GeopositionContext::default();
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        old_context.wifi_context.push(test_wifi_ap(0));
        old_context.cell_tower_context.push(test_cell_tower(0));
        assert!(!eviction.is_significant_displacement_indicated(&old_context, &old_context));

        let new_context = GeopositionContext::default();
        assert!(eviction.is_significant_displacement_indicated(&old_context, &new_context));
        assert!(eviction.is_significant_displacement_indicated(&new_context, &old_context));
    }

    #[test]
    fn has_common_wifi_ap_and_cell_tower_only_cell_id_matters() {
        let eviction = HasCommonWifiApAndCellTower;
        let old_context = GeopositionContext {
            wifi_context: vec![test_wifi_ap(1)],
            cell_tower_context: vec![test_cell_tower(1)],
        };
        for wifi_ap in [test_wifi_ap(1), test_wifi_ap(2)] {
            for cell_tower in [test_cell_tower(1), test_cell_tower(2)] {
                let new_context = GeopositionContext {
                    wifi_context: vec![wifi_ap.clone()],
                    cell_tower_context: vec![cell_tower.clone()],
                };
                let same = new_context.wifi_context == old_context.wifi_context
                    && new_context.cell_tower_context == old_context.cell_tower_context;
                assert_eq!(
                    !same,
                    eviction.is_significant_displacement_indicated(&old_context, &new_context)
                );
            }
        }
    }

    #[test]
    fn duplicates_pair_up_one_to_one() {
        // Two copies in `a` and one in `b` share one item, as std::set_intersection.
        let a = ["x", "x", "y"];
        let b = ["x", "z"];
        assert_eq!(1, common_count(&a, &b, |s: &&str| s));
        assert_eq!(1, common_count(&b, &a, |s: &&str| s));
    }
}
