// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `extensions/common` in this slice:
//!
//! - `extensions/common/constants.{h,cc}`: module [`constants`].
//! - `extensions/common/api/declarative_net_request/constants.{h,cc}`: module
//!   [`declarative_net_request_constants`].
//! - `extensions/common/api/messaging/message.{h,cc}`: module
//!   [`messaging_message`].
//! - `extensions/common/api/web_request/web_request_resource_type.{h,cc}`:
//!   module [`web_request_resource_type`].
//! - `extensions/common/event_matcher.{h,cc}`: module [`event_matcher`].
//! - `extensions/common/extension_features.{h,cc}`: module
//!   [`extension_features`].
//! - `extensions/common/icons/extension_icon_variants_diagnostics.{h,cc}`:
//!   module [`icon_variants_diagnostics`].
//! - `extensions/common/switches.{h,cc}`: module [`switches`].
//!
//! The types of `extensions/common/mojom/` that these files use are in module
//! [`mojom`], since no crate has them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `kUseItemSnippetsAPI` in `extension_features.h` has no definition in
//!   `extension_features.cc` or in the source tree, so there is no feature in
//!   [`extension_features`] for it.
//! - The default of `kCWSReviewPromptingNativeUI` and of
//!   `kExtensionsMenuAccessControl` is given for Linux only. Their Android
//!   defaults are not used.
//! - The `#if` branches for Windows, Apple, Android and Fuchsia are not ported.
//!
//! ## Tests not ported
//!
//! No unit test file for these sources is in the source tree, so there are no
//! C++ tests to port. The tests in this crate check the values and behaviour
//! that the C++ code gives.
//!
//! ## Differences from the C++
//!
//! - The C++ global state is passed in. `switches::are_extensions_on_*_allowed`
//!   take a [`chromium_base::feature::FeatureList`] and a
//!   [`chromium_base::command_line::CommandLine`].
//! - Where the C++ has a `#if` for ChromeOS and Linux with a different value,
//!   both values are given: `extension_misc::CHROME_VOX_EXTENSION_ID_CHROMEOS`
//!   and `CHROME_VOX_EXTENSION_ID_LINUX`, `extension_features::WEBSTORE_HOSTED_APP`
//!   and `WEBSTORE_HOSTED_APP_CHROMEOS`. `extension_misc::is_quick_office_extension`
//!   takes the platform as a parameter. The ChromeOS-only constants and
//!   functions are always present.
//! - For the Google Chrome branding flags, the default of a build without Google
//!   Chrome branding is used.
//! - Every `char` array of the C++ is a `&str` with the same text. Every
//!   `base::FilePath::CharType` array is a `&str` with the same text too, and no
//!   `base::FilePath` is made.
//! - `WebRequestResourceType` and `Diagnostic` are plain Rust enums and structs.
//!   `Diagnostic::default()` is the value-initialized `Diagnostic()` of the C++,
//!   with a `None` message.
//! - `RulesetId` is a newtype of `i32`, with the invalid value -2 as in the C++
//!   `base::IdType`.
//! - `Message` stores JSON text as `Vec<u8>`, since the C++ `std::string` can hold
//!   any bytes. `Message::clone_with` takes a [`PendingRemoteCloner`] for the
//!   mojo clones, and `&mut self`, because the Blink shallow clone works on the
//!   message in place.
//! - `Message::take_structured_message` leaves an empty structured message in
//!   place, and the `CHECK`s of the C++ are `assert!`s with a `# Panics` note.
//!
//! [`PendingRemoteCloner`]: third_party_blink_s1::cloneable_message::PendingRemoteCloner

pub mod constants;
pub mod declarative_net_request_constants;
pub mod event_matcher;
pub mod extension_features;
pub mod icon_variants_diagnostics;
pub mod messaging_message;
pub mod mojom;
pub mod switches;
pub mod web_request_resource_type;
