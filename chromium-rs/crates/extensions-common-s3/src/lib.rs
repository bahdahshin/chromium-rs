// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `extensions/common` and its declarative API.
//!
//! C++ files covered, with the module of each:
//!
//! - `extensions/common/api/declarative/declarative_constants.{h,cc}`:
//!   [`declarative_constants`]
//! - `extensions/common/api/messaging/port_id.{h,cc}`: [`port_id`]
//! - `extensions/common/error_utils.{h,cc}`: [`error_utils`]
//! - `extensions/common/feature_switch.{h,cc}`: [`feature_switch`]
//! - `extensions/common/features/feature_channel.{h,cc}`: [`feature_channel`]
//! - `extensions/common/features/feature_session_type.{h,cc}`:
//!   [`feature_session_type`]
//! - `extensions/common/icons/extension_icon_set.{h,cc}`:
//!   [`extension_icon_set`]
//! - `extensions/common/permissions/base_set_operators.h`: [`base_set_operators`]
//! - `extensions/common/url_pattern.{h,cc}`: [`url_pattern`]
//! - `gin/public/gin_embedders.h`: [`gin_embedders`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ipc/param_traits_macros.h` has only macros. They generate the IPC
//!   `ParamTraits` of the legacy IPC system, which no crate ports, so there is
//!   no code here for them.
//! - `FeatureSwitch`: the C++ singletons are held by [`feature_switch::CommonSwitches`],
//!   which the caller keeps. The Windows and macOS default of the prompt for
//!   external extensions is kept with `cfg!`.
//! - `url_pattern`: the ICU calls are not linked. IDNA is taken as an
//!   `third_party_api::icu::Idna` argument and case normalization as a
//!   `url_pattern::CaseCanonicalizer` argument; the methods without those
//!   arguments use a fallback that does no IDNA and no case normalization.
//!
//! ## Tests not ported
//!
//! - `extensions/common/icons/extension_icon_set_unittest.cc` and the other
//!   unit tests of the covered files are ported in their modules.
//! - `extensions/common/url_pattern_unittest.cc`: the tests are ported in
//!   [`url_pattern::tests`], with `TestIdna` and `TestCase` as stand-ins for the
//!   ICU calls that the C++ test uses, and a `RuleList` for the public
//!   suffix list that the C++ test gets from the registry graph built at
//!   compile time.
//!
//! ## Differences from the C++
//!
//! - The C++ globals of `feature_channel` and `feature_session_type` are
//!   thread-local here, since the tests run on several threads.
//! - `PortId::context_id` is `Option<UnguessableToken>`, where `None` is the
//!   empty token of the C++ default constructor. No other token is empty.
//! - `FeatureSwitch` takes the command line as an argument, where the C++ reads
//!   `base::CommandLine::ForCurrentProcess()`.
//! - `UrlPattern` and its methods take `&str` for patterns, so invalid UTF-8
//!   cannot be given. URL paths and the unescaped path may be bytes.
//! - `GetAsString()` returns a new `String`, since the C++ cache is not needed.
//! - `BaseSetOperators` is not a template over the derived set type. It is
//!   over the element type, and the operations return `BaseSetOperators`.

pub mod base_set_operators;
pub mod declarative_constants;
pub mod error_utils;
pub mod extension_icon_set;
pub mod feature_channel;
pub mod feature_session_type;
pub mod feature_switch;
pub mod gin_embedders;
pub mod port_id;
pub mod url_pattern;
