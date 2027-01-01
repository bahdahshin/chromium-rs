// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/browsing_data/content/shared_worker_info.h` and `.cc`: a
//! description of a Shared Worker.

use third_party_blink_s3::storage_key::StorageKey;
use url_s2::gurl::GURL;

/// `blink::mojom::SharedWorkerSameSiteCookies`, from
/// `third_party/blink/public/mojom/worker/shared_worker_info.mojom`. The
/// mojom enum is not in `chromium-mojom`, so it is written here. The order
/// of the values is the order of the mojom enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SharedWorkerSameSiteCookies {
    All,
    #[default]
    None,
}

/// `browsing_data::SharedWorkerInfo`: information about a Shared Worker.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedWorkerInfo {
    pub worker: GURL,
    pub name: String,
    pub storage_key: StorageKey,
    pub same_site_cookies: SharedWorkerSameSiteCookies,
}

impl SharedWorkerInfo {
    /// `SharedWorkerInfo::SharedWorkerInfo`.
    pub fn new(
        worker: GURL,
        name: String,
        storage_key: StorageKey,
        same_site_cookies: SharedWorkerSameSiteCookies,
    ) -> Self {
        SharedWorkerInfo {
            worker,
            name,
            storage_key,
            same_site_cookies,
        }
    }

    /// `SharedWorkerInfo::operator<`. Compares `worker`, `name`, `storage_key`
    /// and `same_site_cookies` in that order, as `std::tie` does: a field is
    /// less when it is less, and the next field decides when neither is less.
    pub fn less_than(&self, other: &Self) -> bool {
        if self.worker < other.worker {
            return true;
        }
        if other.worker < self.worker {
            return false;
        }
        if self.name < other.name {
            return true;
        }
        if other.name < self.name {
            return false;
        }
        if self.storage_key < other.storage_key {
            return true;
        }
        if other.storage_key < self.storage_key {
            return false;
        }
        self.same_site_cookies < other.same_site_cookies
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_blink_s3::storage_key::StorageKeyEnv;
    use url_parse_s1::{gurl, Url};

    use super::*;

    fn storage_key(origin: &str) -> StorageKey {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let features = FeatureList::default();
        let env = StorageKeyEnv {
            deps: &deps,
            graph: &graph,
            features: &features,
        };
        StorageKey::create_from_string_for_testing(&env, origin)
    }

    #[test]
    fn default_same_site_cookies_is_none() {
        assert_eq!(
            SharedWorkerSameSiteCookies::default(),
            SharedWorkerSameSiteCookies::None
        );
    }

    #[test]
    fn less_than_compares_fields_in_order() {
        let a = SharedWorkerInfo::new(
            gurl("https://a.com/worker.js"),
            "x".to_string(),
            storage_key("https://a.com"),
            SharedWorkerSameSiteCookies::None,
        );
        let b = SharedWorkerInfo::new(
            gurl("https://b.com/worker.js"),
            "x".to_string(),
            storage_key("https://a.com"),
            SharedWorkerSameSiteCookies::None,
        );
        assert!(a.less_than(&b));
        assert!(!b.less_than(&a));
        assert!(!a.less_than(&a));

        let named = SharedWorkerInfo::new(
            gurl("https://a.com/worker.js"),
            "y".to_string(),
            storage_key("https://a.com"),
            SharedWorkerSameSiteCookies::None,
        );
        assert!(a.less_than(&named));
        assert!(!named.less_than(&a));

        let all = SharedWorkerInfo {
            same_site_cookies: SharedWorkerSameSiteCookies::All,
            ..a.clone()
        };
        assert!(all.less_than(&a));
        assert!(!a.less_than(&all));
    }
}
