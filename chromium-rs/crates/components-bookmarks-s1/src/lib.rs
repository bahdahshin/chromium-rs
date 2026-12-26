// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of one slice of Chromium's bookmarks browser and
//! common code, with the commerce and content settings files that they use.
//!
//! C++ files covered:
//!
//! - `components/bookmarks/browser/`: `bookmark_model_observer.h`,
//!   `base_bookmark_model_observer.{h,cc}`, `bookmark_undo_provider.h`,
//!   `titled_url_match.{h,cc}`, `titled_url_node.h`, `url_and_title.h`.
//! - `components/bookmarks/common/`: `bookmark_constants.{h,cc}`,
//!   `storage_file_encryption_type.h`, `url_load_stats.{h,cc}`,
//!   `user_folder_load_stats.h`, `bookmark_metrics.{h,cc}`.
//! - `components/content_settings/core/common/`: `content_settings_metadata.{h,cc}`,
//!   `pref_names.h`.
//! - `components/commerce/core/`: `commerce_types.{h,cc}`,
//!   `commerce_info_cache.{h,cc}`, `web_wrapper.{h,cc}`, `web_extractor.{h,cc}`.
//!
//! ## Not ported
//!
//! - `pref_names.h`: the three names that are only compiled for Android. The
//!   ChromeOS names are ported.
//! - `BookmarkNode` and `BookmarkPermanentNode` (`bookmark_node.h`) are not in
//!   this crate. The observer and undo traits take the node types as associated
//!   types, `Node` and `PermanentNode`.
//! - `base::CheckedObserver`: the observer lists of `chromium-base` hold weak
//!   references, so an observer that is gone is not called. The check that the
//!   C++ observer list makes is not repeated.
//! - `WebExtractor`'s `WeakPtrFactory` is private and has no accessor in the
//!   header, so there is nothing to port for it.
//! - `UrlInfo`'s `friend class ShoppingService` in `ProductInfo` is an access
//!   rule only. The fields are public here.
//!
//! ## Tests not ported
//!
//! None. The tests of `titled_url_match_unittest.cc`,
//! `commerce_info_cache_unittest.cc` and `content_settings_metadata_unittest.cc`
//! are ported with the same inputs and expected values. The clock that
//! `content_settings_metadata_unittest.cc` overrides is passed in as a
//! parameter.
//!
//! ## Differences from the C++
//!
//! - Observers are called through `&self`, because `ObserverList` gives shared
//!   references. An observer that changes its state uses interior mutability.
//! - `base::Location` is `remoting_base_s1::loggable::Location`, the stand-in
//!   that the other ports use.
//! - Histograms and user actions are recorded in a thread-local store, read
//!   with [`bookmark_metrics::histograms`] and [`bookmark_metrics::user_actions`]. The
//!   recorded values are the numbers that C++ records. Bucket limits are not
//!   applied.
//! - `base::FilePath::CharType` is `char` on Linux, so the file names in
//!   `bookmark_constants` are `&str`.
//! - `std::u16string` is `Vec<u16>` when owned and `&[u16]` when borrowed.
//!   `std::string` fields are `String`, which holds UTF-8. Data from outside
//!   that is not UTF-8 must be converted by the caller before it is stored in
//!   these fields. The caching keys of `CommerceInfoCache` are the bytes of the
//!   URL spec, which may hold any bytes.
//! - `base::CancelableOnceClosure` is the trait `CancelableOnceClosure`, which
//!   the caller implements. Only `Cancel()` is called.
//! - `base::Time::Now()` is taken as a `now` parameter, or from the system
//!   clock in `RuleMetaData::compute_lifetime`.
//! - `TitledUrlMatch::node` is a reference with a lifetime, instead of a raw
//!   pointer.
//! - `RuleMetaData` can be copied with `Clone`. C++ makes the copy constructor
//!   private and provides `Clone()`.
//! - The `DCHECK_EQ` in `TitledUrlMatch::replace_offsets_in_match_positions` is
//!   a `debug_assert`. When `offsets` is shorter than two values per match, the
//!   Rust loop stops at the last complete pair.
//! - `WebWrapper::GetWeakPtr()` is `WebWrapper::get_weak_ptr`, which takes an
//!   `Rc`, because a weak pointer needs a shared object.

pub mod base_bookmark_model_observer;
pub mod bookmark_constants;
pub mod bookmark_metrics;
pub mod bookmark_model_observer;
pub mod bookmark_undo_provider;
pub mod commerce_info_cache;
pub mod commerce_types;
pub mod content_settings_metadata;
pub mod pref_names;
pub mod storage_file_encryption_type;
pub mod titled_url_match;
pub mod titled_url_node;
pub mod url_and_title;
pub mod url_load_stats;
pub mod user_folder_load_stats;
pub mod web_extractor;
pub mod web_wrapper;
