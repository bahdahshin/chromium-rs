// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/services`, `components/page_info` and
//! `components/pdf` that this slice covers.
//!
//! ## State
//!
//! This crate has not been accepted, because nine files are not ported.
//!
//! ## Files ported
//!
//! - `components/pdf/common/pdf_util.{h,cc}`: [`pdf_util`].
//! - `components/page_info/core/merchant_trust_validation.{h,cc}`:
//!   [`merchant_trust_validation`].
//! - `components/page_info/core/merchant_trust_service.{h,cc}`:
//!   [`merchant_trust_service`], with all ten of its unit tests.
//! - `components/services/app_service/public/cpp/icon_coalescer.{h,cc}`:
//!   [`icon_coalescer`], with its four unit tests.
//!
//! ## Not ported
//!
//! Not ported yet (see `PORTED.tsv`):
//! - `components/services/app_service/public/cpp/app_capability_access_cache_wrapper.{h,cc}`
//! - `components/services/storage/public/cpp/compression.{h,cc}`
//! - `components/services/storage/public/mojom/buckets/bucket_locator_mojom_traits.{h,cc}`
//! - `components/device_signals/core/common/scoped_platform_wrapper.{h,cc}`
//! - `components/device_signals/core/system_signals/executable_metadata_service.{h,cc}`
//! - `components/device_signals/core/system_signals/file_system_service.{h,cc}`
//! - `components/pdf/browser/pdf_stream_delegate.{h,cc}`
//! - `components/pdf/browser/plugin_response_writer.{h,cc}`
//! - `components/pdf/browser/pdf_url_loader_request_interceptor.{h,cc}`
//!
//! ## Tests not ported
//!
//! The unit tests of the files that are not ported yet.
//!
//! ## Differences from the C++
//!
//! - `HashFile` takes the SHA-256 implementation as a `Primitives` argument and
//!   returns the digest as raw bytes. Its `base::File` is a `std::fs::File`.
//! - `ReportPDFLoadStatus` records into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in. The C++ uses the global UMA histogram.
//! - `BUILDFLAG(ENABLE_EXTENSIONS)` is the constant [`pdf_util::ENABLE_EXTENSIONS`],
//!   which is `true`. Both branches are in the code.

//! ## Differences from the C++ (merchant trust service)
//!
//! - The service takes its optimization guide permission as a trait
//!   ([`merchant_trust_service::OptimizationGuidePermission`]). Its feature
//!   overrides are in the service, and it records user actions through
//!   [`merchant_trust_service::UserActionRecorder`].
//! - The merchant count rating is `i32` in the proto and `u32` in
//!   [`chromium_base`]'s `MerchantData`; a negative count becomes 0.

pub mod hashing_utils;
pub mod icon_coalescer;
pub mod merchant_trust_service;
pub mod merchant_trust_validation;
pub mod pdf_util;
