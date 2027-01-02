// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/webapps/isolated_web_apps`
//! download, error and reading code, and of the small files of
//! `components/` and `gin/` that this slice lists.
//!
//! The files of this slice are ported. Three C++ tests need a real WebBundle
//! parser and test data that are not in the source tree. See "Tests not
//! ported" below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/webapps/isolated_web_apps/error/uma_logging.{h,cc}`: [`uma_logging`]
//! - `components/continuous_search/common/title_validator.{h,cc}`: [`title_validator`]
//! - `components/reading_list/core/offline_url_utils.{h,cc}`: [`offline_url_utils`]
//! - `components/security_interstitials/core/ssl_error_options_mask.{h,cc}`:
//!   [`ssl_error_options_mask`]
//! - `components/schema_org/common/time.{h,cc}`: [`schema_org_time`]
//! - `components/tab_groups/token_id.h`: [`token_id`]
//! - `components/ntp_tiles/custom_links_util.h`: [`custom_links_util`]
//! - `components/guest_view/browser/bad_message.{h,cc}`: [`guest_view_bad_message`]
//! - `components/sharing_message/sharing_constants.{h,cc}`: [`sharing_constants`]
//! - `components/regional_capabilities/eea_countries_ids.h`: [`eea_countries_ids`]
//! - `components/no_state_prefetch/common/no_state_prefetch_utils.{h,cc}`:
//!   [`no_state_prefetch_utils`]
//! - `components/user_data_importer/common/importer_url_row.{h,cc}`:
//!   [`importer_url_row`]
//! - `components/user_data_importer/common/imported_bookmark_entry.{h,cc}`:
//!   [`imported_bookmark_entry`]
//! - `components/login/secure_module_util_chromeos.{h,cc}`:
//!   [`secure_module_util_chromeos`]
//! - `components/consent_auditor/consent_auditor.h`, as an interface:
//!   [`consent_auditor`]
//! - `gin/time_clamper.{h,cc}`: [`time_clamper`]
//! - `components/webapps/isolated_web_apps/download/bundle_downloader.{h,cc}`:
//!   [`bundle_downloader`]
//! - `components/webapps/isolated_web_apps/reading/mojo_web_bundle_parser.{h,cc}`:
//!   [`mojo_web_bundle_parser`]
//! - `components/webapps/services/web_app_origin_association/web_app_origin_association_parser.{h,cc}`:
//!   [`web_app_origin_association_parser`]
//! - `components/webapps/services/web_app_origin_association/web_app_origin_association_uma_util.{h,cc}`
//!   is ported in `components_enterprise_s3`. [`web_app_origin_association_uma_util`]
//!   gives the names that this crate uses.
//! - `components/user_prefs/user_prefs.{h,cc}`: [`user_prefs`]
//! - `components/account_id/mojom/account_id_mojom_traits.h`:
//!   [`account_id_mojom_traits`]
//!
//! ## Not ported
//!
//! Nothing in the files of this slice is left out.
//!
//! ## Tests not ported
//!
//! - `components/webapps/isolated_web_apps/reading/mojo_web_bundle_parser_unittest.cc`:
//!   `MojoWebBundleParserTest.ParseGoldenFile`,
//!   `MojoSignedWebBundleParserTest.ParseSignedWebBundle` (three parameters)
//!   and `MojoWebBundleParserTest.ParseWebBundleWithRelativeUrls`. They read
//!   `.wbn` and `.swbn` files under `components/test/data/web_package`, which
//!   are not in the source tree, and they use the real `WebBundleParser`, which
//!   no crate provides.
//!
//! The tests of the other files are ported, with the same inputs and expected
//! values, with these differences:
//!
//! - `mojo_web_bundle_parser_unittest.cc`: `UseMockFactory`, `Close` and
//!   `CloseWithReadInFlight` are ported against a fake parser that does what
//!   the real parser does when it is closed or when a read is in flight. The C++
//!   tests use the real factory.
//! - `web_app_origin_association_parser_unittest.cc`: `EmptyStringNull` checks
//!   only that the parse fails. The C++ test also checks the text of the JSON
//!   error, which `base/json/json_reader.cc` makes. chromium-base's JSON reader
//!   gives no error text, so the text is not compared here.
//! - `user_prefs_unittest.cc`: `ArePrefsLoaded` and `ArePrefsLoaded_Statuses`
//!   use a test-only `PersistentPrefStore`, because no crate provides
//!   `TestingPrefStore`.
//!
//! ## Differences from the C++
//!
//! - Strings of bytes stay `&[u8]` and `Vec<u8>`, as in the C++ `std::string`.
//!   UTF-16 text is `&[u16]` and `Vec<u16>`.
//! - `title_validator`: the ASCII version treats the bytes 0x80 to 0xFF as
//!   control characters, as the C++ does where `char` is signed.
//! - `time_clamper`: `RESOLUTION_MICROS` is 5, the value on Linux and ChromeOS.
//!   The Android value is not ported. The secret of `TimeClamper::new()` comes
//!   from the standard library, not from `base::RandUint64`.
//! - `schema_org_time`: a number that is not followed by a unit gives `None`,
//!   and so does an unknown unit.
//! - `offline_url_utils`: the paths are `PathBuf`s. The MD5 comes from an
//!   `ObsoletePrimitives` that the caller supplies, and the crate does not
//!   implement MD5.
//! - `uma_logging`: histograms go to a [`chromium_base::metrics::Histograms`]
//!   recorder that the caller passes in, not to the global UMA.
//! - `guest_view_bad_message`: the `ChildProcessId` overload takes the host that
//!   `RenderProcessHost::FromID` found, and `None` when it found none. The log
//!   line is not ported.
//! - `token_id`: `GenerateNew` takes the random source as a parameter.
//! - `consent_auditor`: `GenerateSessionId` takes the random source as a
//!   parameter. `SessionId` is the `Uuid` of `components_enterprise_s3`.
//! - `secure_module_util_chromeos`: the file reading runs on a background
//!   thread, and the callback runs on that thread. The result is cached in a
//!   static atomic.
//! - `bundle_downloader`: the loader reports its net error to the callback,
//!   instead of the callback reading it from the loader. Downloaded bytes are
//!   `Vec<u8>`. `ScopedTempFile` is a local stand-in for the temporary file
//!   class of `base`.
//! - `mojo_web_bundle_parser`: `base::File` is the trait `BundleFile`. Closing
//!   the file runs on the calling thread, and the callback is posted to the
//!   task queue, because the callbacks are `Box<dyn FnOnce>` and are not
//!   `Send`. `CHECK` is `assert!` and `DCHECK` is `debug_assert!`. The base URL
//!   is the mojom `Url`.
//! - `web_app_origin_association_parser`: the JSON reader is the trait
//!   `JsonReaderWithError`, which the caller supplies, because chromium-base
//!   reads JSON without the error text of `base::JSONReader`.
//!   `ParseWebAppOriginAssociations` records the parse result in the
//!   [`Histograms`](chromium_base::metrics::Histograms) that the caller passes.
//! - `user_prefs`: the `SupportsUserData` context is the trait of this module.
//!   The `PrefService` is held as a `Weak`, as the C++ holds it without owning
//!   it. `ArePrefsLoaded` and `Get` accept a context that is never null.
//! - `account_id_mojom_traits`: chromium-mojom does not generate the
//!   `account_id.mojom` module, so the mojom struct and enum are written here,
//!   with the fields of that file.

pub mod account_id_mojom_traits;
pub mod bundle_downloader;
pub mod consent_auditor;
pub mod custom_links_util;
pub mod eea_countries_ids;
pub mod guest_view_bad_message;
pub mod imported_bookmark_entry;
pub mod importer_url_row;
pub mod mojo_web_bundle_parser;
pub mod no_state_prefetch_utils;
pub mod offline_url_utils;
pub mod schema_org_time;
pub mod secure_module_util_chromeos;
pub mod sharing_constants;
pub mod ssl_error_options_mask;
pub mod time_clamper;
pub mod title_validator;
pub mod token_id;
pub mod uma_logging;
pub mod user_prefs;
pub mod web_app_origin_association_parser;
pub mod web_app_origin_association_uma_util;
