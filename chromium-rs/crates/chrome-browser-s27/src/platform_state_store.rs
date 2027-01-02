// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/incident_reporting/platform_state_store.{h,cc}`.
//!
//! Only Windows stores the incident state, in the registry. On Linux and
//! ChromeOS [`load`] returns nothing and [`store`] does nothing. The functions
//! that serialize the state and read or write the store exist only in the
//! Windows build, so they are not ported.

use chromium_base::value::Dict;

/// The result of loading platform-specific state. This is a histogram type; do
/// not reorder. Only the Windows build produces these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformStateStoreLoadResult {
    Success = 0,
    ClearedData = 1,
    ClearedNoData = 2,
    DataClearFailed = 3,
    OpenFailed = 4,
    ReadFailed = 5,
    ParseError = 6,
}

/// Loads the platform-specific storage for `profile`. Returns `None` if there
/// is no such storage for the current platform, in case of error as well.
/// Otherwise returns a (possibly empty) dictionary. On Linux there is no
/// storage, so this always returns `None`.
pub fn load<P: ?Sized>(_profile: &P) -> Option<Dict> {
    None
}

/// Stores the state for `profile` in `incidents_sent` into platform-specific
/// storage, if there is such storage for the current platform. On Linux this
/// does nothing.
pub fn store<P: ?Sized>(_profile: &P, _incidents_sent: &Dict) {}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    struct FakeProfile;

    #[test]
    fn load_without_platform_storage_is_none() {
        assert_eq!(None, load(&FakeProfile));
    }

    #[test]
    fn store_without_platform_storage_does_nothing() {
        let mut incidents = Dict::new();
        incidents.insert("2".to_owned(), Value::Dict(Dict::new()));
        store(&FakeProfile, &incidents);
        assert_eq!(None, load(&FakeProfile));
    }

    #[test]
    fn load_result_values_match_the_histogram() {
        assert_eq!(0, PlatformStateStoreLoadResult::Success as i32);
        assert_eq!(1, PlatformStateStoreLoadResult::ClearedData as i32);
        assert_eq!(2, PlatformStateStoreLoadResult::ClearedNoData as i32);
        assert_eq!(3, PlatformStateStoreLoadResult::DataClearFailed as i32);
        assert_eq!(4, PlatformStateStoreLoadResult::OpenFailed as i32);
        assert_eq!(5, PlatformStateStoreLoadResult::ReadFailed as i32);
        assert_eq!(6, PlatformStateStoreLoadResult::ParseError as i32);
    }
}
