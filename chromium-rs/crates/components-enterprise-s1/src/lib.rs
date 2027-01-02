// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/enterprise/browser/reporting/common_pref_names.{h,cc}`:
//!   [`common_pref_names`].
//! - `components/enterprise/client_certificates/core/private_key_types.{h,cc}`:
//!   [`private_key_types`].
//! - `components/enterprise/connectors/core/reporting_constants.h`:
//!   [`reporting_constants`].
//! - `components/enterprise/data_controls/core/browser/component.{h,cc}`:
//!   [`data_controls_component`].
//! - `components/enterprise/net/core/features.{h,cc}`:
//!   [`enterprise_net_features`].
//! - `components/enterprise/net/core/types.{h,cc}`: [`enterprise_net_types`].
//! - `components/themes/cross_device/theme_comparer.h`: [`theme_comparer`].
//! - `components/sync_bookmarks/synced_bookmark_tracker_entity.{h,cc}`:
//!   [`synced_bookmark_tracker_entity`].
//! - `components/passage_embeddings/core/passage_embeddings_types.{h,cc}`:
//!   [`passage_embeddings_types`].
//! - `components/url_pattern/url_pattern_util.{h,cc}`: [`url_pattern_util`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/enterprise/data_controls/core/browser/component.cc`: the
//!   `ChromeOS` function `GetComponentProtoMapping` is ported. Its
//!   `::dlp::DlpComponent` proto is not in the source tree, so
//!   [`data_controls_component::DlpComponent`] is a Rust enum with the C++ names
//!   and no wire numbers.
//! - `components/enterprise/client_certificates/core/private_key_types`: the
//!   `client_certificates_pb::PrivateKey` proto is not in `chromium-proto`. The
//!   enum is written in [`private_key_types`] with the numbers of the `.proto`
//!   file of the source tree.
//! - The `ENTERPRISE_PROXY` buildflag is generated at build time and is not in
//!   the source tree. [`enterprise_net_features`] is ported as if it is on.
//! - `components/enterprise/net/core/types.cc`: the defaulted copy and move
//!   operations are Rust's own, and are not written out.
//! - `components/enterprise/net/core/features.cc`: the Android and iOS defaults
//!   of the three features, and the iOS default of
//!   `kEnableStaticErrorPageRedirectParam`, are not ported.
//! - `components/enterprise/connectors/core/reporting_constants.h` has no `.cc`
//!   file and no code. Its values are all ported.
//! - The `base::FeatureParam<std::string>` of `kAllowedAuthDomainsParam` is
//!   read as text from the feature list, because `chromium_base` has no string
//!   parameter type.
//!
//! ## Tests not ported
//!
//! None of the C++ files has a unit test in the source tree. The tests of this
//! crate were written from the C++ code, with values derived from it.
//!
//! ## Differences from the C++
//!
//! - Feature flags and parameters are read from a [`chromium_base::feature::FeatureList`]
//!   that the caller passes in. The C++ reads the global one.
//! - [`synced_bookmark_tracker_entity::SyncedBookmarkTrackerEntity`] is generic
//!   over the bookmark node handle, because `bookmarks::BookmarkNode` is not in
//!   this crate. Its `base::PassKey` is a [`synced_bookmark_tracker_entity::PassKey`]
//!   token, which the tracker's crate creates. Methods that hash the specifics
//!   take the hashing primitives, and the deletion takes the Chromium version
//!   string, because the C++ gets them from global state.
//! - [`passage_embeddings_types::Embedder`] is held as
//!   `Rc<RefCell<dyn Embedder>>`, and a [`passage_embeddings_types::Job`] holds a
//!   `Weak` to it. `Job::drop` borrows the embedder mutably, so a job must not
//!   be dropped while the embedder is already borrowed.
//! - `Embedding::new` checks that the data is not empty with `assert!`. The C++
//!   check has `NotFatalUntil::M152`, so before that milestone it only dumps
//!   and continues with empty data. Here it panics. The unit length is checked
//!   with `debug_assert!`.
//! - [`url_pattern_util`] returns `Result<String, InvalidArgumentError>` in place
//!   of `base::expected<std::string, absl::Status>`. The only status code the C++
//!   file uses is `kInvalidArgument`. `HostnameEncodeCallback` takes the IDNA
//!   service, which is ICU in C++. A host of more than `i32::MAX` bytes is refused
//!   with an error.
//! - The error text of `IPv6HostnameEncodeCallback` shows a non-ASCII byte as
//!   U+FFFD, since a `&str` cannot hold part of a character.
//! - `Embedding::score_with` sums over the shorter of the two embeddings. The
//!   lengths are compared with `debug_assert_eq!` only.

pub mod common_pref_names;
pub mod data_controls_component;
pub mod enterprise_net_features;
pub mod enterprise_net_types;
pub mod passage_embeddings_types;
pub mod private_key_types;
pub mod reporting_constants;
pub mod synced_bookmark_tracker_entity;
pub mod theme_comparer;
pub mod url_pattern_util;
