// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of `components/payments`, `components/download`,
//! `components/browsing_data`, `components/browser_actuator`,
//! `components/contextual_tasks`, `components/language_detection`,
//! `components/multistep_filter`, `components/os_crypt` and
//! `components/openscreen_platform`. Only part of the slice is ported: see
//! "Not ported".
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/payments/content/utility/fingerprint_parser.{h,cc}`, with all
//!   its unit tests. See [`fingerprint_parser`].
//! - `components/payments/core/payments_validators.{h,cc}`, with the tests of
//!   `payments_validators_unittest.cc`. See [`payments_validators`].
//! - `components/payments/core/payment_details_validation.{h,cc}`, with the
//!   tests of `payment_details_validation_unittest.cc`. See
//!   [`payment_details_validation`].
//! - `components/download/network/download_http_utils.{h,cc}`, with the tests
//!   of `download_http_utils_unittest.cc`. See [`download_http_utils`].
//! - `components/payments/core/web_payments_telemetry.{h,cc}`, with the tests
//!   of `web_payments_telemetry_unittest.cc`. See [`web_payments_telemetry`].
//! - `components/browser_actuator/colocation/colocation_proof_builder.{h,cc}`,
//!   with the tests of `colocation_proof_builder_unittest.cc`. See
//!   [`colocation_proof_builder`].
//! - `components/browser_actuator/public/profile_registry/profile_registry_entry_serializer.{h,cc}`,
//!   with the tests of its unit test file. See
//!   [`profile_registry_entry_serializer`].
//! - `components/multistep_filter/core/multistep_filter_util.{h,cc}`, with the
//!   tests of `multistep_filter_util_unittest.cc`. See [`multistep_filter_util`].
//! - `components/multistep_filter/core/data_models/suggestions_consent_state.h`.
//!   See [`suggestions_consent_state`].
//! - `components/multistep_filter/core/annotation_index/annotation_index_client.h`
//!   (interface only). See [`annotation_index_client`].
//! - `components/os_crypt/async/browser/dpapi_key_provider.{h,cc}`, with the
//!   tests of `dpapi_key_provider_unittest.cc`. See [`dpapi_key_provider`].
//! - `components/contextual_tasks/public/account_utils.{h,cc}`, with the tests
//!   of `account_utils_unittest.cc`. See [`account_utils`].
//! - `components/language_detection/core/ngram_hash_ops_utils.{h,cc}`, with
//!   the tests of `ngram_hash_ops_utils_unittest.cc`. See
//!   [`ngram_hash_ops_utils`].
//! - `components/download/internal/background_service/navigation_monitor_impl.{h,cc}`,
//!   with the tests of `navigation_monitor_impl_unittest.cc`. See
//!   [`navigation_monitor_impl`].
//! - `components/browsing_data/content/canonical_cookie_hash.{h,cc}`. See
//!   [`canonical_cookie_hash`].
//! - `components/browsing_data/content/conditional_cache_counting_helper.{h,cc}`.
//!   See [`conditional_cache_counting_helper`].
//! - `components/browsing_data/content/browsing_data_quota_helper.{h,cc}`: the
//!   trait, `QuotaInfo` and the deleter, which posts the deletion to an IO
//!   thread task runner trait. See [`browsing_data_quota_helper`].
//! - `components/openscreen_platform/event_trace_logging_platform.{h,cc}`,
//!   with the tests of `event_trace_logging_platform_unittest.cc`. Open
//!   Screen's trace API, Chrome's trace macros and perfetto's session
//!   observers are the traits of [`event_trace_logging_platform`]. See
//!   [`event_trace_logging_platform`].
//! - `components/language_detection/core/browser/language_detection_model_service.{h,cc}`.
//!   The base class and the Optimization Guide are traits. The file has no
//!   unit test. See [`language_detection_model_service`].
//! - `components/browser_actuator/public/browser_actuator_log_service.h`: the
//!   trait only. See [`browser_actuator_log_service`].
//!
//! ## Not ported
//!
//! These files are not ported in this crate yet. Each is listed as `missing`
//! in PORTED.tsv with its reason:
//!
//! - `components/browser_actuator/public/browser_actuator_log_service.cc`: it
//!   has only a defaulted constructor and destructor, and a trait has no
//!   constructor.
//! - `components/browsing_data/content/browsing_data_quota_helper_impl.cc`
//!   (class `BrowsingDataQuotaHelperImpl`): no slice has this file. Its unit
//!   test `browsing_data_quota_helper_unittest.cc` tests that class, so it is
//!   not ported. `BrowsingDataQuotaHelper::Create`, which is defined in that
//!   file, returns a `BrowsingDataQuotaHelperImpl` and is not ported for the
//!   same reason. The deleter `BrowsingDataQuotaHelperDeleter::destruct` is
//!   ported, and the `QuotaInfo` constructors are ported. The defaulted
//!   constructor and destructor of `BrowsingDataQuotaHelper` have no Rust
//!   counterpart, because a trait has no constructor.
//!
//! The unit tests of the ported files are listed under "Ported". The two
//! `FUZZ_TEST` harnesses of `web_payments_telemetry_unittest.cc` are ported as
//! one test, `fuzz_harness_inputs_do_not_panic`, with a fixed set of inputs.
//! No fuzzing engine generates inputs here.
//!
//! ## Differences from the C++
//!
//! - `fingerprint_string_to_byte_array` takes `&[u8]`, as the C++ takes bytes.
//!   Input that is not ASCII is rejected with the same message.
//! - `payments_validators` uses plain character checks where the C++ uses RE2
//!   patterns `[A-Z]{3}`, `[A-Z]{2}` and `-?[0-9]+(\.[0-9]+)?`. The text of the
//!   error messages is the same.
//! - A C++ null `AddressErrorsPtr`, `PayerErrorsPtr` or
//!   `PaymentValidationErrorsPtr` is `None` in the Rust functions. The
//!   generated mojom structs are not nullable in Rust, so nested fields are
//!   always present.
//! - The C++ `std::string*` error message is `Option<&mut String>`. `None`
//!   is the C++ `nullptr`.
//! - `download::ParseRangeHeader` is named `parse_range_header_of_request`,
//!   because `http_util::http_util::parse_range_header` has the same name.
//! - `DPAPIKeyProvider` (`dpapi_key_provider`) is Windows-only in C++ (it
//!   calls `CryptUnprotectData` from `windows.h`), and the file has no
//!   preprocessor guard. It is ported against the `DpapiUnprotect` and
//!   `LocalStatePrefs` traits. The tests use a fake DPAPI, not the real one,
//!   and a fixed key instead of random bytes.
//! - `EventTraceLoggingPlatform` is registered with the trace backend
//!   through a `Weak` reference, and the backend is an `Rc<dyn TraceBackend>`.
//!   `get_instance` keeps one platform per thread in a `thread_local!`, because
//!   the platform holds `Rc`s. The trace events are records of the backend,
//!   not perfetto events, so the flow tests check the records and link them in
//!   the test, as the trace processor would.
//! - `openscreen::TraceCategory` and `openscreen::Error::Code` are not in the
//!   tree. [`event_trace_logging_platform::TraceCategory`] and
//!   [`event_trace_logging_platform::ErrorCode`] have only the values that the
//!   C++ tests use. The text of events and error codes comes from the backend.
//! - The `openscreen::Clock` time point counts microseconds from the
//!   `base::TimeTicks` origin, as [`event_trace_logging_platform::ClockTimePoint`].
//! - `LanguageDetectionModelService` holds its provider and its Optimization
//!   Guide through traits. The observer that the guide holds has a `Weak`
//!   reference to the service, so the two do not keep each other alive.
//! - `NavigationMonitorImpl` keeps the weak pointer of the C++ through an
//!   anchor object that is owned by `Rc`. `weak_anchor` gives the pointer, and
//!   `shutdown` invalidates it.
//! - The UKM recorder and the histograms are passed as parameters, not read
//!   from globals. Test fakes stand in for `ukm::UkmRecorder` and the
//!   histogram recorder.
//! - The ciphers used by the `os_crypt` tests are fakes, not AES-GCM.
//! - `multistep_filter_util` uses a small suffix list in its tests, not the
//!   full public suffix list, which this crate does not have. `is_url_subsumed_by`
//!   compares the base spec up to the first `?` or `#`, and counts query
//!   parameters as a multiset.
//! - `ngram_hash_ops_utils` uses `char::is_alphabetic` for `isalpharune`, and
//!   the single-character lowercase mapping for `tolowerrune`. The input is
//!   bytes. Decoding stops at the first invalid UTF-8 sequence, as
//!   `charntorune` does in C++.
//! - `canonical_cookie_hash` uses `persistent_hash`, which is `SuperFastHash`
//!   with the little-endian reads of the C++ code. The host of a partition key
//!   comes from `SchemefulSite::get_url`.
//! - `conditional_cache_counting_helper` takes the network context as a
//!   parameter, not a `StoragePartition`. The callback is called with
//!   `(false, ERR_FAILED)` if the network context drops it without running it.
//! - `colocation_proof_builder` and `profile_registry_entry_serializer` use
//!   protobuf messages written in `colocation_proto.rs` and
//!   `profile_registry_proto.rs`, with the wire helpers of `chromium_proto`.
//!   The colocation test signs with a fake HMAC key, not ECDSA P-256.

pub mod account_utils;
pub mod annotation_index_client;
pub mod browser_actuator_log_service;
pub mod browsing_data_quota_helper;
pub mod canonical_cookie_hash;
pub mod colocation_proof_builder;
pub mod colocation_proto;
pub mod conditional_cache_counting_helper;
pub mod download_http_utils;
pub mod dpapi_key_provider;
pub mod event_trace_logging_platform;
pub mod fingerprint_parser;
pub mod language_detection_model_service;
pub mod multistep_filter_util;
pub mod navigation_monitor_impl;
pub mod ngram_hash_ops_utils;
pub mod payment_details_validation;
pub mod payments_validators;
pub mod profile_registry_entry_serializer;
pub mod profile_registry_proto;
pub mod suggestions_consent_state;
pub mod web_payments_telemetry;
