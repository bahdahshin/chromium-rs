// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/initiator_lock_compatibility.{h,cc}`.
//!
//! The crash key is a `static` that the scope sets and clears. In C++ it is a
//! pointer from `base::debug::AllocateCrashKeyString`. The `Size64` key here
//! keeps at most 64 bytes, as the C++ key does.

use components_crash_s1::crash_key::{CrashKeyString, ScopedCrashKeyString};
use url_s3::origin::Origin;

/// `network::InitiatorLockCompatibility`. The values are logged to UMA, so
/// they must not change. They are kept in sync with
/// `RequestInitiatorOriginLockCompatibility` in `tools/metrics/histograms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum InitiatorLockCompatibility {
    /// The request came from a browser process, so the lock does not apply.
    BrowserProcess = 0,
    /// The request initiator origin lock is missing. For historical context see
    /// https://crbug.com/1098938.
    NoLock = 1,
    /// The request initiator is missing. The renderer has a bug or has been
    /// compromised.
    NoInitiator = 2,
    /// The request initiator is compatible with the lock: it is opaque, or it is
    /// equal to the lock.
    CompatibleLock = 3,
    /// The request initiator is incompatible with the lock. Known cases: HTML
    /// Imports (see https://crbug.com/871827#c9).
    IncorrectLock = 4,
}

impl InitiatorLockCompatibility {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IncorrectLock;
}

/// `network::VerifyRequestInitiatorLock`: checks that `request_initiator`
/// matches `request_initiator_origin_lock`.
///
/// This should only be called for requests from renderer processes (ones that
/// are not covered by the kExcludedPlugin exception).
pub fn verify_request_initiator_lock(
    request_initiator_origin_lock: Option<&Origin>,
    request_initiator: Option<&Origin>,
) -> InitiatorLockCompatibility {
    let Some(lock) = request_initiator_origin_lock else {
        return InitiatorLockCompatibility::NoLock;
    };
    let Some(initiator) = request_initiator else {
        return InitiatorLockCompatibility::NoInitiator;
    };
    if initiator == lock {
        return InitiatorLockCompatibility::CompatibleLock;
    }
    // An opaque initiator is always allowed. In particular, a factory locked to
    // a non-opaque lock may be used by an opaque initiator, for example when the
    // factory is inherited by a data: URL frame.
    //
    // Upstream note (lukasza, nasko): also consider equality of precursor origins (e.g. if
    // `initiator` is opaque, then its precursor origin should match the `lock`
    // [or the lock's precursor if the lock is also opaque]).
    if initiator.opaque() {
        return InitiatorLockCompatibility::CompatibleLock;
    }
    InitiatorLockCompatibility::IncorrectLock
}

/// The crash key for the request initiator origin lock, `Size64`.
static REQUEST_INITIATOR_ORIGIN_LOCK_CRASH_KEY: CrashKeyString<64> =
    CrashKeyString::new("request_initiator_origin_lock");

/// `network::debug::ScopedRequestInitiatorOriginLockCrashKey`: sets the crash
/// key to the origin lock while this value is alive, and clears it on drop. An
/// absent lock sets the key to `nullptr`, as `url::debug::ScopedOriginCrashKey`
/// does.
#[must_use]
pub struct ScopedRequestInitiatorOriginLockCrashKey {
    _scope: ScopedCrashKeyString<'static, CrashKeyString<64>>,
}

impl ScopedRequestInitiatorOriginLockCrashKey {
    pub fn new(request_initiator_origin_lock: Option<&Origin>) -> Self {
        let value = match request_initiator_origin_lock {
            Some(origin) => origin.get_debug_string(false),
            None => b"nullptr".to_vec(),
        };
        Self {
            _scope: ScopedCrashKeyString::new(&REQUEST_INITIATOR_ORIGIN_LOCK_CRASH_KEY, &value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_s2::url_util::UrlFunctions;

    fn origin_of(deps: &impl UrlFunctions, url: &str) -> Origin {
        Origin::create(deps, &url_parse_s1::gurl(url))
    }

    #[test]
    fn verify_request_initiator_origin_lock() {
        let deps = url_parse_s1::Url::default();
        let opaque_origin = Origin::new();
        let opaque_origin2 = Origin::new();
        let ip_origin1 = origin_of(&deps, "http://127.0.0.1/");
        let ip_origin1_with_different_port = origin_of(&deps, "http://127.0.0.1:1234/");
        let ip_origin2 = origin_of(&deps, "http://217.17.45.162/");
        let example_com = origin_of(&deps, "http://example.com");
        let foo_example_com = origin_of(&deps, "http://foo.example.com");
        let bar_example_com = origin_of(&deps, "http://bar.example.com");
        let foo_example_com_dot = origin_of(&deps, "http://foo.example.com.");
        let bar_foo_example_com = origin_of(&deps, "http://bar.foo.example.com");
        let other_site = origin_of(&deps, "http://other.com");

        // Cases without a lock.
        assert_eq!(
            verify_request_initiator_lock(None, None),
            InitiatorLockCompatibility::NoLock
        );

        // An opaque initiator is always safe (and so results in
        // kCompatibleLock). An opaque lock is only compatible with an opaque
        // initiator.
        let v =
            |lock: &Origin, init: &Origin| verify_request_initiator_lock(Some(lock), Some(init));
        assert_eq!(
            v(&bar_foo_example_com, &opaque_origin),
            InitiatorLockCompatibility::CompatibleLock
        );
        assert_eq!(
            v(&opaque_origin, &opaque_origin2),
            InitiatorLockCompatibility::CompatibleLock
        );
        assert_eq!(
            v(&opaque_origin, &bar_foo_example_com),
            InitiatorLockCompatibility::IncorrectLock
        );

        // Regular origin equality.
        assert_eq!(
            v(&bar_foo_example_com, &bar_foo_example_com),
            InitiatorLockCompatibility::CompatibleLock
        );
        // Regular origin inequality.
        assert_eq!(
            v(&bar_foo_example_com, &other_site),
            InitiatorLockCompatibility::IncorrectLock
        );

        // IP addresses have to be special-cased in some places (e.g. they
        // shouldn't be subject to DomainIs / eTLD+1 comparisons).
        assert_eq!(
            v(&ip_origin1, &ip_origin2),
            InitiatorLockCompatibility::IncorrectLock
        );
        assert_eq!(
            v(&ip_origin1, &ip_origin1),
            InitiatorLockCompatibility::CompatibleLock
        );

        // Compatibility check shouldn't strip the lock down to eTLD+1.
        assert_eq!(
            v(&foo_example_com, &bar_example_com),
            InitiatorLockCompatibility::IncorrectLock
        );

        // Site != origin.
        assert_eq!(
            v(&example_com, &bar_foo_example_com),
            InitiatorLockCompatibility::IncorrectLock
        );
        assert_eq!(
            v(&foo_example_com, &bar_foo_example_com),
            InitiatorLockCompatibility::IncorrectLock
        );
        assert_eq!(
            v(&ip_origin1, &ip_origin1_with_different_port),
            InitiatorLockCompatibility::IncorrectLock
        );

        // The trailing dot.
        assert_eq!(
            v(&foo_example_com_dot, &foo_example_com),
            InitiatorLockCompatibility::IncorrectLock
        );
        assert_eq!(
            v(&foo_example_com, &foo_example_com_dot),
            InitiatorLockCompatibility::IncorrectLock
        );
    }

    #[test]
    fn values_match_uma_enum() {
        assert_eq!(InitiatorLockCompatibility::BrowserProcess as i32, 0);
        assert_eq!(InitiatorLockCompatibility::NoLock as i32, 1);
        assert_eq!(InitiatorLockCompatibility::NoInitiator as i32, 2);
        assert_eq!(InitiatorLockCompatibility::CompatibleLock as i32, 3);
        assert_eq!(InitiatorLockCompatibility::IncorrectLock as i32, 4);
        assert_eq!(
            InitiatorLockCompatibility::MAX_VALUE,
            InitiatorLockCompatibility::IncorrectLock
        );
    }
}
