// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::StorageAccessStatusCache` from
//! `net/url_request/storage_access_status_cache.h`.
//!
//! The C++ class holds a `net::cookie_util::StorageAccessStatus`. That enum is
//! in `net/cookies/cookie_util.h`, which is not ported yet. The cache is
//! generic over the status type, so the enum is not defined twice.

/// The state of a [`StorageAccessStatusCache`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum State<S> {
    /// The status is not set yet.
    Unset,
    /// The request is first-party, so no storage access status applies.
    FirstParty,
    /// The status of a third-party context.
    Status(S),
}

/// `net::StorageAccessStatusCache`: the storage access status of a request,
/// which is computed once and then kept.
#[derive(Clone, Debug)]
pub struct StorageAccessStatusCache<S> {
    state: State<S>,
}

impl<S> Default for StorageAccessStatusCache<S> {
    /// The default cache is unset.
    fn default() -> Self {
        Self {
            state: State::Unset,
        }
    }
}

impl<S: Clone> StorageAccessStatusCache<S> {
    /// `StorageAccessStatusCache(optional<status>)`. A value sets the status.
    /// `None` means the request is first-party.
    pub fn new(storage_access_status: Option<S>) -> Self {
        let state = match storage_access_status {
            Some(status) => State::Status(status),
            None => State::FirstParty,
        };
        Self { state }
    }

    /// `GetStatusForThirdPartyContext`: the cached status, or `None` for a
    /// first-party request. C++ aborts with `CHECK(IsSet())` when the cache is
    /// unset. Here an unset cache also gives `None`, and a debug build asserts.
    pub fn get_status_for_third_party_context(&self) -> Option<S> {
        debug_assert!(self.is_set(), "the storage access status is not set");
        match &self.state {
            State::Status(status) => Some(status.clone()),
            State::Unset | State::FirstParty => None,
        }
    }

    /// `IsSet`: whether the status has been set, to a value or to first-party.
    pub fn is_set(&self) -> bool {
        !matches!(self.state, State::Unset)
    }

    /// `Reset`: the cache is unset again.
    pub fn reset(&mut self) {
        self.state = State::Unset;
    }
}

impl<S: PartialEq + Clone> PartialEq<S> for StorageAccessStatusCache<S> {
    /// `operator==(cache, status)`: true only when the cache holds `status`.
    fn eq(&self, other: &S) -> bool {
        self.get_status_for_third_party_context().as_ref() == Some(other)
    }
}

#[cfg(test)]
mod unittest_cases {
    //! The cases of `storage_access_status_cache_unittest.cc`, with the same
    //! inputs and expected values. The C++ death tests check `CHECK`, which
    //! aborts in every build. The Rust checks are `debug_assert`s, so their
    //! cases only run in a debug build, which is the build the tests use.
    use super::*;

    /// The three values of `cookie_util::StorageAccessStatus`.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Status {
        None,
        Inactive,
        Active,
    }

    #[test]
    fn default_constructor() {
        let status: StorageAccessStatusCache<Status> = StorageAccessStatusCache::default();
        assert!(!status.is_set());
    }

    #[test]
    fn constructor_with_value() {
        let status = StorageAccessStatusCache::new(Some(Status::Active));
        assert!(status.is_set());
        assert_eq!(
            status.get_status_for_third_party_context(),
            Some(Status::Active)
        );
    }

    #[test]
    fn constructor_with_none_is_first_party() {
        let status = StorageAccessStatusCache::<Status>::new(None);
        assert!(status.is_set());
        assert_eq!(status.get_status_for_third_party_context(), None);
    }

    #[test]
    fn equality_operator_with_value() {
        let status = StorageAccessStatusCache::new(Some(Status::Active));
        assert!(status == Status::Active);
        assert!(status != Status::None);
        assert!(status != Status::Inactive);
    }

    #[test]
    #[should_panic]
    fn equality_operator_without_value() {
        let status = StorageAccessStatusCache::<Status>::default();
        let _ = status == Status::None;
    }

    #[test]
    #[should_panic]
    fn get_status_for_third_party_context_unset() {
        let status = StorageAccessStatusCache::<Status>::default();
        let _ = status.get_status_for_third_party_context();
    }

    #[test]
    fn reset() {
        let mut status = StorageAccessStatusCache::new(Some(Status::Active));
        assert!(status.is_set());
        status.reset();
        assert!(!status.is_set());
    }

    #[test]
    #[should_panic]
    fn get_status_for_third_party_context_after_reset() {
        let mut status = StorageAccessStatusCache::new(Some(Status::Active));
        status.reset();
        let _ = status.get_status_for_third_party_context();
    }
}
