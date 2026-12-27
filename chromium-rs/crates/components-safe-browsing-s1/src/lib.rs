// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/safe_browsing` (core browser and content browser).
//!
//! ## State
//!
//! This crate has not been accepted, because some files, among them the
//! navigation observer helpers, are not ported.
//!
//! ## Ported files
//!
//! - `core/browser/db/v4_rice.h` and `.cc`: module `v4_rice`.
//! - `core/browser/db/v5_rice.h` and `.cc`: module `v5_rice`.
//! - `core/browser/db/v5_hash_list_rice_decoder.h` and `.cc`: module `v5_hash_list_rice_decoder`.
//! - `core/browser/db/sb_store_file_format.h`: module `sb_store_file_format`.
//! - `core/browser/db/sb_protocol_config.h` and `.cc`: module `sb_protocol_config`.
//! - `core/browser/download/download_check_result.h` and `.cc`: module `download_check_result`.
//! - `core/browser/client_side_detection/csd_model_type.h`: module `csd_model_type`.
//! - `content/browser/notification_content_detection/notification_content_detection_constants.h` and `.cc`: module `notification_content_detection_constants`.
//! - `content/browser/web_contents_key.h` and `.cc`: module `web_contents_key`.
//! - `core/browser/client_side_detection/intelligent_scan_delegate/intelligent_scan_delegate.h` and `.cc`: module `intelligent_scan_delegate`.
//! - `core/browser/referrer_chain_provider.h`: module `referrer_chain_provider`.
//! - `core/browser/password_protection/request_canceler.h` and `.cc`: module `request_canceler`.
//!
//! ## Not ported
//!
//! - `core/browser/client_side_detection/intelligent_scan_delegate/intelligent_scan_delegate_base.h` and `.cc`.
//! - `content/browser/navigation_observer/safe_browsing_navigation_observer_manager_util.h` and `.cc`.
//! - `content/browser/password_protection/request_canceler_content.h` and `.cc`, and the `RequestCanceler::CreateRequestCanceler` factories of the content and iOS files that define them.
//! - `content/common/file_type_policies/file_type_policies_prefs.h` and `.cc`.
//! - `content/common/safe_browsing_mojom_traits.h`.
//! - `content/resources/real_time_url_checks_allowlist/v5_rice_decoder_tool.cc` (a command line tool).
//! - `core/browser/password_protection/password_reuse_detection_manager_client.h` and `core/browser/safe_browsing_sync_observer.h` (interfaces).
//!
//! The rows of PORTED.tsv that say `missing` are these files and their functions.
//!
//! ## Tests not ported
//!
//! These C++ unit tests are not ported yet:
//!
//! - `core/browser/db/v5_rice_unittest.cc` and `core/browser/db/v5_hash_list_rice_decoder_unittest.cc`: all tests are ported (in `v5_rice` and `v5_hash_list_rice_decoder`).
//! - `core/browser/db/v4_rice_unittest.cc`: all 17 tests are ported in `v4_rice`.
//! - `core/browser/client_side_detection/intelligent_scan_delegate/intelligent_scan_delegate_base_unittest.cc`: not ported.
//! - `content/browser/navigation_observer/safe_browsing_navigation_observer_manager_util_unittest.cc` (5 tests): not ported.
//!
//! ## Differences from the C++
//!
//! - The C++ namespace `v5_rice_utils` is flattened into module `v5_rice`.
//! - `Uint256` is a plain struct with `u128` halves. The C++ `absl::uint128` is `u128`.
//! - `sb_protocol_config::get_sb_protocol_config` takes the API key cache and the product version as
//!   parameters. The C++ reads them from `google_apis` and `version_info`.
//! - `sb_store_file_format::SbStoreFileFormat` holds `&mut` references. The C++ `CHECK`s are `assert`s
//!   with `# Panics` notes.
//! - `web_contents_key::get_web_contents_key` takes `Option<&W>`. A missing WebContents gives key 0, as a
//!   null pointer does in C++.
//! - Serialization of the decoded integers writes big-endian bytes into a `Vec<u8>`, not a `std::string`.
//! - `intelligent_scan_delegate::IntelligentScanDelegate` is a trait that extends `KeyedService`. The C++ overloads and
//!   static members are free functions or associated constants. `IsIntelligentScanAvailable` is the free function
//!   `is_intelligent_scan_available`. Callbacks are `Box<dyn FnOnce(IntelligentScanResult)>`.
//! - `IntelligentScanResult::default()` sets the integer and enum members to zero values (model version 0, model type
//!   `NotSupportedOnDevice`, no reason).
//! - `referrer_chain_provider::ReferrerChainProvider` is a trait with an associated `RenderFrameHost` type. The second
//!   C++ overload of `IdentifyReferrerChainByEventURL` is `identify_referrer_chain_by_event_url_without_frame`.
//!   The C++ `ReferrerChain` (a `RepeatedPtrField`) is a `Vec`.
//! - `request_canceler::RequestCanceler` is a struct, not an abstract class. `base::WeakPtr` is `Weak<RefCell<dyn CancelableRequest>>`.
//!   The C++ destructors have no Rust counterpart: Rust drops the value without a call.
//! - `v4_rice`: `DecodeIntegers` and `DecodePrefixes` append to `Vec<i32>` and `Vec<u32>`, which replace
//!   `RepeatedField<int32_t>` and `std::vector<uint32_t>`. The decoder borrows the encoded data. The output is not
//!   reserved up front, because the count comes from the data.

pub mod csd_model_type;
pub mod download_check_result;
pub mod intelligent_scan_delegate;
pub mod notification_content_detection_constants;
pub mod referrer_chain_provider;
pub mod request_canceler;
pub mod sb_protocol_config;
pub mod sb_store_file_format;
pub mod v4_rice;
pub mod v5_hash_list_rice_decoder;
pub mod v5_rice;
pub mod web_contents_key;
