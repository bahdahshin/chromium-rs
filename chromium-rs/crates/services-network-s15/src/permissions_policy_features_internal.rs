// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/permissions_policy/permissions_policy_features_internal.h`
//! and `.cc`: which hosts may still use `unload` under the deprecation of
//! `unload`, from the `DeprecateUnload*` features.
//!
//! The C++ reads the global `base::FeatureList`. Here the feature list is an
//! argument, so the functions can be tested without a global state. The C++
//! `UnloadDeprecationAllowedHosts` keeps its result in a process-wide static
//! (`base::NoDestructor`). Here the result is kept per thread, in
//! [`unload_deprecation_allowed_hosts_cached`], since the C++ state is
//! initialised on first use and the features are passed in.
//!
//! `base::PersistentHash` (`base/hash/hash.cc`, SuperFastHash) is in no crate.
//! It is ported here from the copy in `components-sync-s1`, and it must not
//! change, since its values are stored.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::strings::trim_ascii_whitespace;
use services_network_s6::features::{
    DEPRECATE_UNLOAD_ALLOWLIST, DEPRECATE_UNLOAD_BUCKET, DEPRECATE_UNLOAD_BY_ALLOW_LIST,
    DEPRECATE_UNLOAD_BY_BUCKET, DEPRECATE_UNLOAD_PERCENT,
};
use url_s3::origin::Origin;

/// `base::flat_set<std::string>`.
pub type HostSet = BTreeSet<String>;

thread_local! {
    /// The `static const base::NoDestructor<HostSet>` of
    /// `UnloadDeprecationAllowedForOrigin`, one per thread.
    static ALLOWED_HOSTS: OnceCell<HostSet> = const { OnceCell::new() };
}

/// `base::PersistentHash` (`base/hash/hash.cc`): SuperFastHash, a hash whose
/// values are stored on disk and must not change.
pub(crate) fn persistent_hash(data: &[u8]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    // Reads a 16-bit little-endian value from the first two bytes of `b`.
    fn get16(b: &[u8]) -> u32 {
        let lo = u32::from(b.first().copied().unwrap_or(0));
        let hi = u32::from(b.get(1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    let mut hash = data.len() as u32;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        hash = hash.wrapping_add(get16(chunk));
        let tmp = (get16(chunk.get(2..).unwrap_or(&[])) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // Handle the end of the data.
    let rem = chunks.remainder();
    match rem.len() {
        3 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 16;
            let last = rem.get(2).copied().unwrap_or(0) as i8 as i32 as u32;
            hash ^= last << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            let first = rem.first().copied().unwrap_or(0) as i8 as i32 as u32;
            hash = hash.wrapping_add(first);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force avalanching of the final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `UnloadDeprecationAllowedHosts`: the hosts of the `allowlist` parameter,
/// split at commas, with white space trimmed and empty names left out.
pub fn unload_deprecation_allowed_hosts(features: &FeatureList) -> HostSet {
    DEPRECATE_UNLOAD_ALLOWLIST
        .get_string(features)
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|host| !host.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The `static base::NoDestructor` of `UnloadDeprecationAllowedForOrigin`: the
/// allowlist of the first call on this thread is kept for later calls.
fn unload_deprecation_allowed_hosts_cached(features: &FeatureList) -> HostSet {
    ALLOWED_HOSTS.with(|cell| {
        cell.get_or_init(|| unload_deprecation_allowed_hosts(features))
            .clone()
    })
}

/// `IsIncludedInGradualRollout`: whether `host` is in the first `percent` of
/// the 100 buckets, for the bucket `bucket`.
pub(crate) fn is_included_in_gradual_rollout(host: &[u8], percent: i32, bucket: i32) -> bool {
    if percent == 100 {
        return true;
    }
    if percent == 0 {
        return false;
    }
    // Hash the host then hash that with the bucket. Without this (by simply
    // adding the bucket afterwards), a user in bucket `hash` is identical to a
    // user in buckets `hash+1`, `hash+2`, ..., `hash+percent-1`. With this, no
    // buckets get identical behaviour.
    let hash = [persistent_hash(host) as u8, bucket as u8];
    let hash_bucket = persistent_hash(&hash) % 100;
    i64::from(hash_bucket) < i64::from(percent)
}

/// `UnloadDeprecationAllowedForHost`: an empty list allows every host.
pub fn unload_deprecation_allowed_for_host(host: &str, hosts: &HostSet) -> bool {
    if hosts.is_empty() {
        return true;
    }
    hosts.contains(host)
}

/// `UnloadDeprecationAllowedForOrigin`.
pub fn unload_deprecation_allowed_for_origin(features: &FeatureList, origin: &Origin) -> bool {
    // With no allowlist and no by-bucket, all hosts are included.
    if !features.is_enabled(&DEPRECATE_UNLOAD_BY_ALLOW_LIST)
        && !features.is_enabled(&DEPRECATE_UNLOAD_BY_BUCKET)
    {
        return true;
    }

    // For opaque origins we want their behaviour to be consistent with their
    // precursor. If the origin is opaque and has no precursor, we will use "",
    // there's not much else we can do in this case.
    let shp = origin.get_tuple_or_precursor_tuple_if_opaque();

    // Only disable unload on http(s):// pages, not chrome:// etc.
    if shp.scheme() != b"http" && shp.scheme() != b"https" {
        return false;
    }

    // The allowlist holds UTF-8 names. A host that is not UTF-8 is in it only
    // if the allowlist is empty, since an empty allowlist allows every host.
    let host_bytes = shp.host();
    let host_text = std::str::from_utf8(host_bytes).ok();

    // Hosts on the allowlist are deprecated regardless of other parameters.
    if features.is_enabled(&DEPRECATE_UNLOAD_BY_ALLOW_LIST) {
        let hosts = unload_deprecation_allowed_hosts_cached(features);
        let allowed = match host_text {
            Some(host) => unload_deprecation_allowed_for_host(host, &hosts),
            None => hosts.is_empty(),
        };
        if allowed {
            return true;
        }
    }

    // If enabled, apply the bucketting.
    if features.is_enabled(&DEPRECATE_UNLOAD_BY_BUCKET) {
        return is_included_in_gradual_rollout(
            host_bytes,
            DEPRECATE_UNLOAD_PERCENT.get(features),
            DEPRECATE_UNLOAD_BUCKET.get(features),
        );
    }

    false
}
