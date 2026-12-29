// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `services/network` and `services/metrics`,
//! and of the content settings types that `CookieSettings` needs.
//!
//! C++ files covered:
//!
//! - `services/network/cookie_settings.{h,cc}`: [`cookie_settings`].
//! - `services/network/public/cpp/network_switches.{h,cc}`:
//!   [`public::cpp::network_switches`].
//! - `services/network/trust_tokens/suitable_trust_token_origin.{h,cc}`:
//!   [`trust_tokens::suitable_trust_token_origin`].
//! - `services/metrics/public/cpp/ukm_recorder.{h,cc}`:
//!   [`metrics::public::cpp::ukm_recorder`].
//! - `services/metrics/public/cpp/ukm_entry_builder.{h,cc}` and
//!   `ukm_entry_builder_base.{h,cc}`: [`metrics::public::cpp::ukm_entry_builder`]
//!   and [`metrics::public::cpp::ukm_entry_builder_base`].
//! - `components/content_settings/core/common/cookie_settings_base.{h,cc}`:
//!   [`components::content_settings::core::common::cookie_settings_base`].
//! - `components/content_settings/core/common/host_indexed_content_settings.{h,cc}`
//!   and `content_settings_rules.h`, which `CookieSettings` uses:
//!   [`components::content_settings::core::common`].
//!
//! Unit tests: `services/network/trust_tokens/suitable_trust_token_origin_unittest.cc`
//! is ported in `trust_tokens::suitable_trust_token_origin_unittest`, and
//! `services/network/cookie_settings_unittest.cc` in
//! [`cookie_settings_unittest`]. Every `TEST_F` and `TEST_P` of both files is
//! ported.
//!
//! The crate uses no `unsafe` code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `net/base/is_potentially_trustworthy.cc`. `IsOriginPotentiallyTrustworthy`
//!   is the trait [`trust_tokens::suitable_trust_token_origin::IsOriginPotentiallyTrustworthy`],
//!   which the caller supplies. `SuitableTrustTokenOrigin::create` calls it.
//! - `services/network/public/cpp/permissions_policy/permissions_policy.{h,cc}`,
//!   the class `network::PermissionsPolicy`. Its implementation file is in no
//!   slice, and its header is in no crate. The storage access functions of
//!   `cookie_settings_base` take the small trait
//!   [`components::content_settings::core::common::cookie_settings_base::PermissionsPolicy`]
//!   instead, which the caller implements.
//!
//! ## Tests not ported
//!
//! None. All 60 `TEST_F` and `TEST_P` cases of
//! `services/network/cookie_settings_unittest.cc` are ported in
//! `cookie_settings_unittest`, and the three of
//! `suitable_trust_token_origin_unittest.cc` in its module. The storage access
//! cases that need `network::PermissionsPolicy` use the test stand-in described
//! under "Differences from the C++".
//!
//! ## Differences from the C++
//!
//! - The C++ reads the global `base::FeatureList` and the built-in public
//!   suffix list. [`cookie_settings::CookieSettings::with_features`] takes a
//!   copy of the feature list and an `Rc<dyn SuffixSet>`.
//!   [`cookie_settings::CookieSettings::new`] uses the features at the time of
//!   the call, and a small suffix list (`com`, `org`, `test`, `net`, `co.uk`).
//!   Registrable domains under other public suffixes are not the same as in
//!   C++ in that case.
//! - The clock that decides whether a content setting has expired is passed to
//!   [`cookie_settings::CookieSettings::with_clock`]. `new` and `with_features`
//!   use the system clock, as `base::DefaultClock` does.
//! - `IsThirdPartyRequest` is `!SiteForCookies::IsFirstParty(url)` with the
//!   suffix list above. The C++ uses `net::StaticCookiePolicy` with
//!   `BLOCK_ALL_THIRD_PARTY_COOKIES`, which calls the same `IsFirstParty`.
//! - The storage access tests use [`cookie_settings_unittest`]'s
//!   `TestPermissionsPolicy` in place of `network::PermissionsPolicy`. It keeps
//!   the allowed origins and `matches_all_origins` of the C++ declaration, and
//!   it answers only for `storage-access`. The C++ class is not ported.
//! - In `GetCookieAccessSemanticsForDomain` and `GetCookieScopeSemanticsForDomain`,
//!   a setting that is neither allow nor block gives
//!   `CookieAccessSemantics::Unknown` or `CookieScopeSemantics::Unknown` in the
//!   Rust, and debug builds assert.
//! - `UkmRecorder::get_source_id_from_scope_impl` (and the `get_source_id_for_*`
//!   functions that call it) updates the URL only when a recorder is set on the
//!   thread with `ukm_recorder::set_delegating_recorder`. Otherwise the URL is
//!   not recorded, and the SourceId is still returned.
//! - `CookieSettingWithMetadata::default()` has the mechanism `None`.
//! - `SuitableTrustTokenOrigin` dereferences to `url::Origin` through
//!   [`std::ops::Deref`], which is the C++ implicit conversion.
//! - Trust-token tests: [`trust_tokens::suitable_trust_token_origin_unittest`]
//!   replaces `net::IsOriginPotentiallyTrustworthy` with `TestTrust`, for the
//!   three origins of those tests only.

pub mod components {
    pub mod content_settings {
        pub mod core {
            pub mod common {
                pub mod content_settings_rules;
                pub mod cookie_settings_base;
                pub mod host_indexed_content_settings;
            }
        }
    }
}

pub mod cookie_settings;

#[cfg(test)]
mod cookie_settings_unittest;

pub mod metrics {
    pub mod public {
        pub mod cpp {
            pub mod ukm_entry_builder;
            pub mod ukm_entry_builder_base;
            pub mod ukm_recorder;
        }
    }
}

pub mod public {
    pub mod cpp {
        pub mod network_switches;
    }
}

pub mod trust_tokens {
    pub mod suitable_trust_token_origin;

    #[cfg(test)]
    mod suitable_trust_token_origin_unittest;
}
