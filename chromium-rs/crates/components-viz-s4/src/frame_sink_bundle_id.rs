// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/surfaces/frame_sink_bundle_id.h`.

use chromium_base::hash::hash_ints32;

/// `viz::FrameSinkBundleId`. The ordering compares the client id first, then
/// the bundle id, as the C++ defaulted `operator<=>` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameSinkBundleId {
    client_id: u32,
    bundle_id: u32,
}

impl FrameSinkBundleId {
    /// `FrameSinkBundleId(client_id, bundle_id)`.
    pub const fn new(client_id: u32, bundle_id: u32) -> Self {
        Self {
            client_id,
            bundle_id,
        }
    }

    /// True unless both ids are zero.
    pub const fn is_valid(&self) -> bool {
        self.client_id != 0 || self.bundle_id != 0
    }

    pub const fn client_id(&self) -> u32 {
        self.client_id
    }

    pub const fn bundle_id(&self) -> u32 {
        self.bundle_id
    }

    /// `FrameSinkBundleId::hash()`: `base::HashInts` of two `uint32_t` values,
    /// which is `HashInts32` in C++.
    pub fn hash(&self) -> usize {
        hash_ints32(self.client_id, self.bundle_id) as usize
    }
}

/// `viz::FrameSinkBundleIdHash`: the hash functor.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameSinkBundleIdHash;

impl FrameSinkBundleIdHash {
    /// `FrameSinkBundleIdHash::operator()`.
    pub fn hash(&self, key: &FrameSinkBundleId) -> usize {
        key.hash()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validity() {
        assert!(!FrameSinkBundleId::default().is_valid());
        assert!(FrameSinkBundleId::new(1, 0).is_valid());
        assert!(FrameSinkBundleId::new(0, 1).is_valid());
    }

    #[test]
    fn ordering_compares_client_then_bundle() {
        assert!(FrameSinkBundleId::new(1, 9) < FrameSinkBundleId::new(2, 0));
        assert!(FrameSinkBundleId::new(2, 1) > FrameSinkBundleId::new(2, 0));
        assert_eq!(FrameSinkBundleId::new(3, 4), FrameSinkBundleId::new(3, 4));
    }

    #[test]
    fn hash_matches_hash_ints() {
        assert_eq!(
            FrameSinkBundleId::new(1, 2).hash(),
            hash_ints32(1, 2) as usize
        );
        assert_eq!(
            FrameSinkBundleIdHash.hash(&FrameSinkBundleId::new(1, 2)),
            FrameSinkBundleId::new(1, 2).hash()
        );
        assert_ne!(
            FrameSinkBundleId::new(1, 2).hash(),
            FrameSinkBundleId::new(2, 1).hash()
        );
    }
}
