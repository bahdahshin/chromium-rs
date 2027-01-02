// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/resource_attribution/origin_in_browsing_instance_context.h`.
//!
//! The header has the declarations of the class, and the defaulted comparisons
//! and `AbslHashValue`. The other member functions are in a `.cc` file that is
//! not in this slice, so they are not ported here.

use std::hash::{Hash, Hasher};

use content_public_s4::browsing_instance_id::BrowsingInstanceId;
use url_s3::origin::Origin;

/// `resource_attribution::OriginInBrowsingInstanceContext`: an origin in a
/// browsing instance. The defaulted `<=>` and `==` compare the origin, then the
/// browsing instance.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OriginInBrowsingInstanceContext {
    /// `origin_`.
    origin: Origin,
    /// `browsing_instance_`.
    browsing_instance: BrowsingInstanceId,
}

impl OriginInBrowsingInstanceContext {
    /// `OriginInBrowsingInstanceContext(const url::Origin&, BrowsingInstanceId)`.
    pub fn new(origin: Origin, browsing_instance: BrowsingInstanceId) -> Self {
        Self {
            origin,
            browsing_instance,
        }
    }
}

/// `AbslHashValue`: hashes the origin and the browsing instance.
impl Hash for OriginInBrowsingInstanceContext {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.origin.hash(state);
        self.browsing_instance.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;

    fn hash_of(context: &OriginInBrowsingInstanceContext) -> u64 {
        let mut hasher = DefaultHasher::new();
        context.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn equal_contexts_compare_and_hash_equal() {
        let a =
            OriginInBrowsingInstanceContext::new(Origin::default(), BrowsingInstanceId::default());
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(a.cmp(&b), std::cmp::Ordering::Equal);
        assert_eq!(hash_of(&a), hash_of(&b));
    }

    #[test]
    fn different_browsing_instances_are_different() {
        // The same origin in both, since each default origin has its own nonce.
        let origin = Origin::default();
        let a = OriginInBrowsingInstanceContext::new(origin.clone(), BrowsingInstanceId::default());
        let b =
            OriginInBrowsingInstanceContext::new(origin, BrowsingInstanceId::from_unsafe_value(1));
        assert_ne!(a, b);
        assert!(a < b);
    }
}
