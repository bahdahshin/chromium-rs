// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice `net-base-s9`: files of `net/base`, `net/ssl`,
//! `net/url_request`, `net/device_bound_sessions`, `pdf`, `third_party/blink`
//! and `ash`.
//!
//! C++ files covered:
//!
//! - `net/base/elements_upload_data_stream.h` and `.cc` as
//!   [`elements_upload_data_stream`]
//! - `net/base/net_string_util_icu.cc` as [`net_string_util_icu`]
//! - `net/base/pickle_url_types.h` as [`pickle_url_types`]
//! - `net/base/url_search_params.h` and `.cc` as [`url_search_params`]
//! - `net/ssl/client_cert_store_empty.h` and `.cc` as
//!   [`client_cert_store_empty`]
//! - `net/url_request/url_request_netlog_params.h` and `.cc` as
//!   [`url_request_netlog_params`]
//! - `net/device_bound_sessions/host_patterns.h` and `.cc` as [`host_patterns`]
//! - `pdf/ui/document_properties.h` and `.cc` as [`document_properties`]
//! - `pdf/pdfium/pdfium_ink_transform.h` and `.cc` as [`pdfium_ink_transform`]
//! - `pdf/draw_utils/page_boundary_intersect.h` and `.cc` as
//!   [`page_boundary_intersect`]
//! - `pdf/pdf_ink_dict_conversions.h` and `.cc` as [`pdf_ink_dict_conversions`]
//! - `third_party/blink/renderer/platform/graphics/color_space_gamut.h` and
//!   `.cc` as [`color_space_gamut`]
//! - `ash/quick_insert/views/quick_insert_positioning.h` and `.cc` as
//!   [`quick_insert_positioning`]
//!
//! ## State
//!
//! This crate has not been accepted, because the reporting job configuration
//! and several other files are not ported.
//!
//! ## Not ported
//!
//! These files of the slice are not ported in this crate yet. Their rows in
//! `PORTED.tsv` say `missing`:
//!
//! - `components/password_manager/core/browser/ui/post_save_compromised_helper.h`
//!   and `.cc`
//! - `components/policy/core/common/cloud/encrypted_reporting_job_configuration.h`
//!   and `.cc`
//! - `ash/dbus/liveness_service_provider.h` and `.cc`,
//!   `ash/dbus/url_handler_service_provider.h` and `.cc`
//! - `ash/lobster/lobster_candidate_store.h` and `.cc`,
//!   `ash/utility/cropping_util.h` and `.cc`,
//!   `ash/webui/eche_app_ui/eche_feature_status_provider.h` and `.cc`
//! - `third_party/blink/common/storage_key/storage_key_mojom_traits.cc`: its
//!   `StructTraits::Read` is not in this crate. The fields are in
//!   `third-party-blink-s10`.
//!
//! `third_party/blink/common/page/content_to_visible_time_request.cc` is
//! implemented in `third-party-blink-s4`, not in this crate.
//!
//! ## Tests not ported
//!
//! The tests of the files that are ported are ported, with the exception of
//! `net/base/upload_file_element_reader_unittest.cc`, which is not ported yet.
//! The tests of the files under "Not ported" are not ported either.
//!
//! ## Differences from the C++
//!
//! - `UrlSearchParams` stores keys and values as `String`. The C++ keeps
//!   `std::string`. The decoding is UTF-8 in both, and the query of a valid
//!   URL is ASCII, so the conversion from bytes is exact.
//! - `IsValidHostPattern` and `MatchesHostPattern` take `&str`. The IP address
//!   check uses `url-s2`'s `host_is_ip_address` with the default URL functions.
//! - `ElementsUploadDataStream` does not use the base class of `net::UploadDataStream`.
//!   It keeps the same state and steps in its own module. Its `NetLogWithSource`
//!   events are not written.

pub mod client_cert_store_empty;
pub mod color_space_gamut;
pub mod document_properties;
#[cfg(test)]
mod document_properties_tests;
pub mod elements_upload_data_stream;
#[cfg(test)]
mod elements_upload_data_stream_tests;
pub mod host_patterns;
pub mod net_string_util_icu;
pub mod page_boundary_intersect;
pub mod pdf_ink_dict_conversions;
#[cfg(test)]
mod pdf_ink_dict_conversions_tests;
pub mod pdfium_ink_transform;
#[cfg(test)]
mod pdfium_ink_transform_tests;
pub mod pickle_url_types;
pub mod quick_insert_positioning;
pub mod upload_file_element_reader;
pub mod url_request_netlog_params;
pub mod url_search_params;
