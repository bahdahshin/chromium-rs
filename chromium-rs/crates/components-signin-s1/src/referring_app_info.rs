// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/referring_app_info/referring_app_info.h` and `.cc`.

use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ReferringAppInfo as ReferringAppInfoProto, ReferringAppInfo_ReferringAppSource,
};
use url_s2::gurl::GURL;

use crate::safe_browsing_web_app_utils::get_safe_browsing_web_app_key;

/// The types of this file that are in `safe_browsing::internal` in C++.
pub mod internal {
    use super::*;

    /// What was found when looking up the referring app.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    #[repr(i32)]
    pub enum GetReferringAppInfoResult {
        NotAttempted = 0,
        ReferringAppNotFoundWebapkNotFound = 1,
        ReferringAppNotFoundWebapkFound = 2,
        ReferringAppFoundWebapkNotFound = 3,
        ReferringAppFoundWebapkFound = 4,
    }

    impl GetReferringAppInfoResult {
        /// `kMaxValue`.
        pub const MAX_VALUE: GetReferringAppInfoResult =
            GetReferringAppInfoResult::ReferringAppFoundWebapkFound;
    }

    /// The referring app and the referring WebAPK of a navigation.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct ReferringAppInfo {
        pub referring_app_source: ReferringAppInfoProtoSource,
        pub referring_app_name: String,
        pub target_url: GURL,
        pub referring_webapk_start_url: GURL,
        pub referring_webapk_manifest_id: GURL,
    }

    /// The source of a referring app name, as in the proto.
    pub type ReferringAppInfoProtoSource = ReferringAppInfo_ReferringAppSource;

    impl Default for ReferringAppInfo {
        fn default() -> ReferringAppInfo {
            ReferringAppInfo {
                referring_app_source:
                    ReferringAppInfo_ReferringAppSource::REFERRING_APP_SOURCE_UNSPECIFIED,
                referring_app_name: String::new(),
                target_url: GURL::default(),
                referring_webapk_start_url: GURL::default(),
                referring_webapk_manifest_id: GURL::default(),
            }
        }
    }

    impl ReferringAppInfo {
        /// `has_referring_app`: a referring app name is set.
        pub fn has_referring_app(&self) -> bool {
            !self.referring_app_name.is_empty()
        }

        /// `has_referring_webapk`: the referring WebAPK start URL is valid.
        pub fn has_referring_webapk(&self) -> bool {
            self.referring_webapk_start_url.is_valid()
        }
    }

    /// `ReferringAppInfoToResult`.
    pub fn referring_app_info_to_result(info: &ReferringAppInfo) -> GetReferringAppInfoResult {
        use GetReferringAppInfoResult as Result;
        match (info.has_referring_app(), info.has_referring_webapk()) {
            (true, true) => Result::ReferringAppFoundWebapkFound,
            (true, false) => Result::ReferringAppFoundWebapkNotFound,
            (false, true) => Result::ReferringAppNotFoundWebapkFound,
            (false, false) => Result::ReferringAppNotFoundWebapkNotFound,
        }
    }
}

/// `GetReferringAppInfoProto`: the proto of a referring app.
pub fn get_referring_app_info_proto(info: &internal::ReferringAppInfo) -> ReferringAppInfoProto {
    let mut referring_app_info_proto = ReferringAppInfoProto::default();
    if info.has_referring_app() {
        referring_app_info_proto.referring_app_name = Some(info.referring_app_name.clone());
        referring_app_info_proto.referring_app_source = Some(info.referring_app_source);
    }
    if info.has_referring_webapk() {
        if let Some(webapk) = get_safe_browsing_web_app_key(
            &info.referring_webapk_start_url,
            &info.referring_webapk_manifest_id,
        ) {
            referring_app_info_proto.referring_webapk = Some(webapk);
        }
    }
    referring_app_info_proto
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::internal::{
        referring_app_info_to_result, GetReferringAppInfoResult, ReferringAppInfo,
    };
    use super::*;

    #[test]
    fn empty_info() {
        let info = ReferringAppInfo::default();
        assert!(!info.has_referring_app());
        assert!(!info.has_referring_webapk());
        assert_eq!(
            referring_app_info_to_result(&info),
            GetReferringAppInfoResult::ReferringAppNotFoundWebapkNotFound
        );
    }

    #[test]
    fn referring_app_only() {
        let info = ReferringAppInfo {
            referring_app_name: "test.app.example".to_string(),
            referring_app_source: ReferringAppInfo_ReferringAppSource::KNOWN_APP_ID,
            ..ReferringAppInfo::default()
        };
        assert!(info.has_referring_app());
        assert!(!info.has_referring_webapk());
        assert_eq!(
            referring_app_info_to_result(&info),
            GetReferringAppInfoResult::ReferringAppFoundWebapkNotFound
        );
    }

    #[test]
    fn referring_webapk_only() {
        let info = ReferringAppInfo {
            referring_webapk_start_url: gurl("https://app.example.test"),
            ..ReferringAppInfo::default()
        };
        assert!(!info.has_referring_app());
        assert!(info.has_referring_webapk());
        assert_eq!(
            referring_app_info_to_result(&info),
            GetReferringAppInfoResult::ReferringAppNotFoundWebapkFound
        );
    }

    #[test]
    fn referring_app_and_webapk() {
        let info = ReferringAppInfo {
            referring_app_name: "test.app.example".to_string(),
            referring_webapk_start_url: gurl("https://app.example.test"),
            ..ReferringAppInfo::default()
        };
        assert!(info.has_referring_app());
        assert!(info.has_referring_webapk());
        assert_eq!(
            referring_app_info_to_result(&info),
            GetReferringAppInfoResult::ReferringAppFoundWebapkFound
        );
    }

    #[test]
    fn create_proto() {
        let info = ReferringAppInfo {
            referring_app_name: "test.app.example".to_string(),
            referring_app_source: ReferringAppInfo_ReferringAppSource::KNOWN_APP_ID,
            referring_webapk_start_url: gurl("https://app.example.test"),
            referring_webapk_manifest_id: gurl("https://app.example.test/id"),
            ..ReferringAppInfo::default()
        };
        let referring_app_info_proto = get_referring_app_info_proto(&info);
        assert!(referring_app_info_proto.has_referring_app_name());
        assert_eq!(
            referring_app_info_proto.referring_app_name(),
            "test.app.example"
        );
        assert_eq!(
            referring_app_info_proto.referring_app_source(),
            ReferringAppInfo_ReferringAppSource::KNOWN_APP_ID
        );
        assert!(referring_app_info_proto.has_referring_webapk());
        assert_eq!(
            referring_app_info_proto
                .referring_webapk()
                .start_url_origin(),
            "app.example.test"
        );
        assert_eq!(
            referring_app_info_proto
                .referring_webapk()
                .id_or_start_path(),
            "id"
        );
    }
}
