// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/browsing_data/chrome_browsing_data_remover_constants.h`:
//! the data types and origin types that Chrome adds to the ones of
//! `content::BrowsingDataRemover`.
//!
//! The Linux and ChromeOS build is used: `DATA_TYPE_WEB_APP_DATA` is only
//! defined on Android, so it is not here, and `ORIGIN_TYPE_EXTENSION` is
//! defined, as in a desktop build with extensions enabled.

use content_public_s5::browsing_data_remover::{
    DataType, OriginType, DATA_TYPE_CACHE, DATA_TYPE_CONTENT_END, DATA_TYPE_COOKIES,
    DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER, DATA_TYPE_DEVICE_BOUND_SESSIONS,
    DATA_TYPE_DOM_STORAGE, DATA_TYPE_DOWNLOADS, DATA_TYPE_MEDIA_LICENSES, DATA_TYPE_NO_CHECKS,
    DATA_TYPE_PREFETCH_CACHE, DATA_TYPE_PRERENDER_CACHE, DATA_TYPE_PRIVACY_SANDBOX,
    ORIGIN_TYPE_CONTENT_END, ORIGIN_TYPE_PROTECTED_WEB, ORIGIN_TYPE_UNPROTECTED_WEB,
};

/// `chrome_browsing_data_remover::DATA_TYPE_EMBEDDER_BEGIN`.
pub const DATA_TYPE_EMBEDDER_BEGIN: DataType = DATA_TYPE_CONTENT_END << 1;
pub const DATA_TYPE_HISTORY: DataType = DATA_TYPE_EMBEDDER_BEGIN;
pub const DATA_TYPE_FORM_DATA: DataType = DATA_TYPE_EMBEDDER_BEGIN << 1;
pub const DATA_TYPE_PASSWORDS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 2;
pub const DATA_TYPE_SITE_USAGE_DATA: DataType = DATA_TYPE_EMBEDDER_BEGIN << 4;
pub const DATA_TYPE_PERSISTENT_PERMISSION: DataType = DATA_TYPE_EMBEDDER_BEGIN << 5;
pub const DATA_TYPE_EXTERNAL_PROTOCOL_DATA: DataType = DATA_TYPE_EMBEDDER_BEGIN << 6;
pub const DATA_TYPE_HOSTED_APP_DATA_TEST_ONLY: DataType = DATA_TYPE_EMBEDDER_BEGIN << 7;
pub const DATA_TYPE_CONTENT_SETTINGS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 8;
pub const DATA_TYPE_BOOKMARKS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 9;
pub const DATA_TYPE_ISOLATED_ORIGINS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 10;
pub const DATA_TYPE_ACCOUNT_PASSWORDS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 11;
pub const DATA_TYPE_LOCAL_CUSTOM_DICTIONARY: DataType = DATA_TYPE_EMBEDDER_BEGIN << 12;
pub const DATA_TYPE_ISOLATED_WEB_APP_COOKIES: DataType = DATA_TYPE_EMBEDDER_BEGIN << 13;
pub const DATA_TYPE_READING_LIST: DataType = DATA_TYPE_EMBEDDER_BEGIN << 14;
pub const DATA_TYPE_TABS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 15;
pub const DATA_TYPE_SEARCH_ENGINE_CHOICE: DataType = DATA_TYPE_EMBEDDER_BEGIN << 16;
pub const DATA_TYPE_PRIVATE_VERIFICATION_TOKENS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 17;
pub const DATA_TYPE_SKILLS: DataType = DATA_TYPE_EMBEDDER_BEGIN << 18;

/// The site data: cookies, storage and the permissions of a site.
pub const DATA_TYPE_SITE_DATA: DataType = DATA_TYPE_COOKIES
    | DATA_TYPE_DOM_STORAGE
    | DATA_TYPE_MEDIA_LICENSES
    | DATA_TYPE_SITE_USAGE_DATA
    | DATA_TYPE_PERSISTENT_PERMISSION
    | DATA_TYPE_EXTERNAL_PROTOCOL_DATA
    | DATA_TYPE_ISOLATED_ORIGINS
    | DATA_TYPE_ISOLATED_WEB_APP_COOKIES
    | DATA_TYPE_PRIVACY_SANDBOX
    | DATA_TYPE_DEVICE_BOUND_SESSIONS
    | DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER
    | DATA_TYPE_PRIVATE_VERIFICATION_TOKENS;

pub const IMPORTANT_SITES_DATA_TYPES: DataType = DATA_TYPE_SITE_DATA | DATA_TYPE_CACHE;

pub const FILTERABLE_DATA_TYPES: DataType = DATA_TYPE_SITE_DATA
    | DATA_TYPE_CACHE
    | DATA_TYPE_DOWNLOADS
    | DATA_TYPE_PREFETCH_CACHE
    | DATA_TYPE_PRERENDER_CACHE;

pub const ALL_DATA_TYPES: DataType = DATA_TYPE_SITE_DATA
    | DATA_TYPE_CACHE
    | DATA_TYPE_DOWNLOADS
    | DATA_TYPE_FORM_DATA
    | DATA_TYPE_HISTORY
    | DATA_TYPE_PASSWORDS
    | DATA_TYPE_CONTENT_SETTINGS
    | DATA_TYPE_BOOKMARKS
    | DATA_TYPE_LOCAL_CUSTOM_DICTIONARY
    | DATA_TYPE_READING_LIST
    | DATA_TYPE_SEARCH_ENGINE_CHOICE;

pub const WIPE_PROFILE: DataType = ALL_DATA_TYPES | DATA_TYPE_NO_CHECKS;

/// `chrome_browsing_data_remover::OriginType`.
pub const ORIGIN_TYPE_EMBEDDER_BEGIN: OriginType = ORIGIN_TYPE_CONTENT_END << 1;

/// Defined because extensions are enabled in the desktop build.
pub const ORIGIN_TYPE_EXTENSION: OriginType = ORIGIN_TYPE_EMBEDDER_BEGIN;

pub const ALL_ORIGIN_TYPES: OriginType =
    ORIGIN_TYPE_UNPROTECTED_WEB | ORIGIN_TYPE_EXTENSION | ORIGIN_TYPE_PROTECTED_WEB;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedder_types_start_after_content_types() {
        assert_eq!(DATA_TYPE_EMBEDDER_BEGIN, DATA_TYPE_CONTENT_END << 1);
        assert_eq!(DATA_TYPE_HISTORY, DATA_TYPE_EMBEDDER_BEGIN);
        assert_eq!(DATA_TYPE_FORM_DATA, DATA_TYPE_EMBEDDER_BEGIN << 1);
        assert_eq!(DATA_TYPE_SKILLS, DATA_TYPE_EMBEDDER_BEGIN << 18);
        assert_eq!(DATA_TYPE_CONTENT_SETTINGS, DATA_TYPE_EMBEDDER_BEGIN << 8);
    }

    #[test]
    fn embedder_types_do_not_overlap_content_types() {
        assert_eq!(DATA_TYPE_SKILLS & DATA_TYPE_CONTENT_END, 0);
        assert_eq!(DATA_TYPE_SKILLS & (DATA_TYPE_CONTENT_END - 1), 0);
    }

    #[test]
    fn important_sites_are_filterable() {
        // The C++ static_assert.
        assert_eq!(IMPORTANT_SITES_DATA_TYPES & !FILTERABLE_DATA_TYPES, 0);
    }

    #[test]
    fn wipe_profile_adds_no_checks_flag() {
        assert_eq!(WIPE_PROFILE, ALL_DATA_TYPES | DATA_TYPE_NO_CHECKS);
        assert_ne!(WIPE_PROFILE & DATA_TYPE_NO_CHECKS, 0);
    }

    #[test]
    fn origin_types() {
        assert_eq!(ORIGIN_TYPE_EMBEDDER_BEGIN, ORIGIN_TYPE_CONTENT_END << 1);
        assert_eq!(ORIGIN_TYPE_EXTENSION, ORIGIN_TYPE_EMBEDDER_BEGIN);
        assert_eq!(
            ALL_ORIGIN_TYPES,
            ORIGIN_TYPE_UNPROTECTED_WEB | ORIGIN_TYPE_EXTENSION | ORIGIN_TYPE_PROTECTED_WEB
        );
    }
}
