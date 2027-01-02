// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the common user education types and feature flags, the product
//! messaging types, the tool types of the TTC component, and the device signal
//! names and common types.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/user_education/common/feature_promo/feature_promo_result.{h,cc}`
//!   in [`feature_promo_result`].
//! - `components/user_education/common/user_education_data.{h,cc}` in
//!   [`user_education_data`].
//! - `components/user_education/common/user_education_features.{h,cc}` in
//!   [`user_education_features`].
//! - `components/user_education/product_messaging/product_messaging_types.{h,cc}`
//!   in [`product_messaging_types`].
//! - `components/ttc/app/public/tool_types.{h,cc}` in [`tool_types`].
//! - `components/device_signals/core/common/signals_constants.{h,cc}` in
//!   [`signals_constants`].
//! - `components/device_signals/core/common/common_types.{h,cc}` in
//!   [`common_types`].
//!
//! ## Not ported
//!
//! - The class-scoped and function-local forms of the product message key
//!   macros (`DECLARE_CLASS_PRODUCT_MESSAGE_KEY`, `DEFINE_CLASS_PRODUCT_MESSAGE_KEY`,
//!   `DEFINE_LOCAL_PRODUCT_MESSAGE_KEY`). Their identifiers are made with
//!   `unique_identifier_value!` from `ui-base-s3`, which can also be used inside
//!   an `impl` block. The declare-and-define form is
//!   [`declare_product_message_key!`].
//! - `DEFINE_PRODUCT_MESSAGE_KEY` and `DECLARE_PRODUCT_MESSAGE_KEY` as separate
//!   macros. The Rust macro does both at once.
//! - The `operator<<` overloads of `std::ostream` are written as `Display`.
//!   The logging is not ported.
//!
//! ## Tests not ported
//!
//! The C++ files have no unit tests in the source tree. The tests in this crate
//! are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `base::CommandLine::ForCurrentProcess()` does not exist here. The rate
//!   limiting functions in [`user_education_features`] take the command line as
//!   a parameter.
//! - The timeout overrides for tests are per thread. `SetTimeoutOverridesForTest`
//!   returns a handle that restores the previous overrides when dropped.
//! - Feature flags are `chromium_base::feature::Feature` constants.
//! - Enum values are Rust-style names. The C++ `kMinValue` and `kMaxValue` are
//!   associated constants. The `Failure` and `FeaturePromoClosedReason` names
//!   are unchanged.
//! - `FeaturePromoResult` is `Option<Failure>` inside. Its comparison with a
//!   `Failure` keeps the C++ rule that `!=` is false for a success.
//! - `ProductMessageKey` orders by identifier. Its `DCHECK` is a
//!   `debug_assert!`. `GetName()` panics where the `CHECK` fails.
//! - The byte strings of the C++ that hold binary data are `Vec<u8>`: the
//!   public key hashes, the SHA-256 hash of a file and the server challenge.
//! - `ToolDefinition::Behavior` and `ToolDefinition::Verbalization` are
//!   top-level enums [`tool_types::Behavior`] and [`tool_types::Verbalization`].
//!   `ToolDefinition` and `ToolRequest` are `Clone`, as their C++ `Clone()`
//!   methods are.
//! - The `ToolResponse` factories are `success`, `success_with_visual_content`,
//!   `error_with_code` and `error_with_message`, because Rust does not allow a
//!   factory and the `error()` accessor to share a name.
//! - `ToolResponse` keeps its result as `Result<Dict, ToolError>`.
//! - `ExecutableMetadata` and `FileSystemItem` compare as in C++. Two fields of
//!   `ExecutableMetadata` are left out of `==`: `is_os_verified` and
//!   `subject_name`.

pub mod common_types;
pub mod feature_promo_result;
pub mod product_messaging_types;
pub mod signals_constants;
pub mod tool_types;
pub mod user_education_data;
pub mod user_education_features;
