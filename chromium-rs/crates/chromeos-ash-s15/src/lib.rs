// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `chromeos/ash/components`: the Kcer token
//! utilities, the ONC translation tables, the OS auth string helpers, the auth
//! hub connector interface and the statistics provider.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/osauth/public/string_utils.h` and `.cc`:
//!   [`string_utils`]. The three `operator<<` overloads are the functions
//!   `write_auth_purpose`, `write_ash_auth_factor` and `write_auth_hub_mode`.
//! - `chromeos/ash/components/osauth/impl/auth_hub_common.h`:
//!   [`auth_hub_common`]. `AuthHubConnector` is the trait of that name.
//! - `chromeos/ash/components/system/statistics_provider.h` and `.cc`:
//!   [`statistics_provider`]. The class `StatisticsProvider` is the trait of
//!   that name. Its constants are copied from the header by script.
//! - `chromeos/ash/components/kcer/kcer_token_utils.h` and `.cc`:
//!   [`kcer_token_utils`]. Everything in both files is ported. The Chaps
//!   client is the trait `HighLevelChapsClient`.
//! - `chromeos/ash/components/network/onc/onc_translation_tables.h` and `.cc`:
//!   [`onc_translation_tables`]. Partly ported, see "Not ported".
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/network/onc/onc_translation_tables.cc`: all the
//!   tables (`kNetworkTypeTable`, `kVPNTypeTable`, `kWiFiSecurityTable` and so
//!   on, the field tables, the nested-dictionary table and the EAP inner tables)
//!   and the functions `GetFieldTranslationTable`,
//!   `GetEapInnerTranslationTableForShillOuter`,
//!   `GetEapInnerTranslationTableForOncOuter` and
//!   `GetPathToNestedShillDictionary`. Their Shill side is made of the constants
//!   of `third_party/cros_system_api/dbus/shill/dbus-constants.h`, which is not
//!   in the source tree. The values were not guessed, so these rows are missing.
//!   The functions `GetShillPropertyName`, `TranslateStringToShill` and
//!   `TranslateStringToONC` are ported, but over tables that the caller passes in.
//!   [`onc_translation_tables::onc_constants`] holds the ONC names, which were
//!   compared with `components/onc/onc_constants.h`.
//! - The `chaps::AttributeList` and the Chaps protocol messages are not ported.
//!   The `AttributeList` here is a list of [`kcer_token_utils::Attribute`].
//! - `chromeos/ash/components/kcer/chaps/high_level_chaps_client.h`: only the
//!   methods that `KcerTokenUtils` calls are in the trait
//!   [`kcer_token_utils::HighLevelChapsClient`]. The implementation is in
//!   another slice.
//! - `chromeos/ash/components/system/statistics_provider.cc`:
//!   `StatisticsProviderSingleton::GetInstance` is the singleton
//!   `StatisticsProviderImpl` of `statistics_provider_impl.h`. That class is not
//!   in this slice, so [`statistics_provider::get_instance`] takes the default
//!   provider as an argument.
//! - `crypto/openssl_util.h` (`OpenSSLErrStackTracer`), `base::Singleton` and
//!   the `DCHECK_CURRENTLY_ON(content::BrowserThread::UI)` checks: not ported.
//!   The thread check is replaced by `Rc`, which is not `Send`.
//!
//! ## Tests not ported
//!
//! The slice lists no C++ unit tests for these files, so none is skipped. The
//! tests of `kcer_token_impl_unittest.cc`, which reach `KcerTokenUtils` through
//! `KcerTokenImpl`, are not ported here.
//!
//! ## Differences from the C++
//!
//! - `kcer_token_utils`: the C++ `KcerTokenUtils` holds a raw pointer to the
//!   Chaps client, which must outlive it. Here the client is an `Rc<C>`. The
//!   object is an `Rc<KcerTokenUtils>`, and its callbacks keep a `Weak` to it,
//!   as the C++ `WeakPtr`s do. A callback whose object is gone is dropped
//!   without running, as in C++.
//! - `kcer_token_utils`: the C++ keeps the `RSA*` and `EC_KEY*` of a key alive
//!   in the callbacks. Here those callbacks take the key from the task that
//!   they carry, and read the same values again. The values are the same.
//! - `kcer_token_utils`: `ImportAllCertsTask` refers to its certificates with
//!   indices into a shared `Rc<Vec<..>>`, where the C++ keeps raw pointers into
//!   a vector.
//! - `kcer_token_utils`: `FORCE_SOFTWARE_ATTRIBUTE` is `CKA_VENDOR_DEFINED + 4`,
//!   as in `chaps_util_impl.cc`. The value `0x80000000` of `CKA_VENDOR_DEFINED`
//!   is not in the source tree, and it was not compared with a header. The
//!   attribute type of `kCkaChromeOsMigratedFromNss` is in
//!   `pkcs11_custom_attributes.h`, which is not in the source tree, so
//!   [`kcer_token_utils::KcerTokenUtils::new`] takes it as an argument.
//! - `kcer_token_utils`: the PKCS#11 values used are those of
//!   `chromeos/constants/pkcs11_definitions.h`, which were compared.
//! - `kcer_token_utils`: the C++ `attemps_left` is `attempts_left`.
//! - `statistics_provider`: the non-const C++ methods take `&self`, so an
//!   implementation keeps its state in cells. The test provider is per thread,
//!   as the tests run on several threads, and it is `&'static` because a
//!   thread-local cannot hold a borrow of a shorter lifetime.
//! - `statistics_provider`: the constants are copied by script from
//!   `statistics_provider.h`, and their values are the same.
//! - `string_utils`: the `std::ostream` of the C++ is a `std::fmt::Write`.
//! - `onc_translation_tables`: the C++ `LOG(ERROR)` in the translation functions
//!   is not written.
//! - `onc_translation_tables::onc_constants`: generated by script from
//!   `components/onc/onc_constants.h`. Names are snake case, so `kTypeL2TP_IPsec`
//!   is `TYPE_L2TP_IPSEC`, and a name that starts with a digit, such as
//!   `8021_X`, gets an `N` in front. The values are the same.

pub mod auth_hub_common;
pub mod kcer_token_utils;
pub mod onc_translation_tables;
pub mod statistics_provider;
pub mod string_utils;
