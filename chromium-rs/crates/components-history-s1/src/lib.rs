// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of one slice of Chromium's history, visited link,
//! bookmark, content settings and ChromeOS network code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/history/core/browser/top_sites_constants.h` as
//!   [`top_sites_constants`]
//! - `components/history/core/browser/features.{h,cc}` as [`features`]
//! - `components/history/core/browser/history_backend_client.{h,cc}` as
//!   [`history_backend_client`]
//! - `components/history/core/browser/history_constants.{h,cc}` as
//!   [`history_constants`]
//! - `components/history/core/browser/history_db_task.h` as
//!   [`history_db_task`]
//! - `components/history/core/browser/keyword_id.h` as [`keyword_id`]
//! - `components/history/core/browser/url_row.{h,cc}` as [`url_row`]
//! - `components/history/core/browser/url_utils.{h,cc}` as [`url_utils`]
//! - `components/history/core/browser/journeys/journey_row.{h,cc}` as
//!   [`journeys::journey_row`]
//! - `components/history/core/browser/journeys/journey.{h,cc}` as
//!   [`journeys::journey`]
//! - `components/history/core/browser/journeys/history_backend_for_journeys_sync.h`
//!   as [`journeys::history_backend_for_journeys_sync`]
//! - `components/visitedlink/core/visited_link.{h,cc}` as [`visited_link`]
//! - `components/segmentation_platform/public/input_context.{h,cc}` as
//!   [`input_context`]
//! - `components/bookmarks/browser/bookmark_uuids.{h,cc}` as [`bookmark_uuids`]
//! - `components/bookmarks/common/bookmark_features.{h,cc}` as
//!   [`bookmark_features`]
//! - `components/leveldb_proto/public/proto_database.{h,cc}` as
//!   [`proto_database`]
//! - `components/content_settings/core/common/content_settings_constraints.{h,cc}`
//!   as [`content_settings_constraints`]
//! - `components/content_settings/core/common/content_settings_types.h` as
//!   [`content_settings_types`]
//! - `components/content_settings/core/common/features.{h,cc}` as
//!   [`content_settings_features`]
//! - `chromeos/ash/components/network/network_ui_data.{h,cc}` as
//!   [`network_ui_data`]
//! - `chromeos/ash/components/network/text_message_suppression_state.h` as
//!   [`text_message_suppression_state`]
//! - `chromeos/ash/components/report/prefs/fresnel_pref_names.{h,cc}` as
//!   [`fresnel_pref_names`]
//!
//! ## Not ported
//!
//! - `features.h` and `features.cc` of `content_settings`: the Android-only
//!   block, with `kDarkenWebsitesCheckboxInThemesSetting` and its parameter
//!   `kDarkenWebsitesCheckboxOptOut`. The features use the Linux defaults.
//! - `history/core/browser/features.cc`: the defaults that depend on Android
//!   or iOS are the Linux values.
//! - `ProtoDatabase::Callbacks::OnCreateCallback`, which needs
//!   `ProtoLevelDBWrapper`. The implementation of `ProtoDatabase` and the
//!   LevelDB options are not in the crates yet. The associated types of the
//!   trait stand for them.
//! - `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()` is a
//!   parameter of `create_simple_options`.
//! - `HistoryBackendObserver` is not ported. It is the `Observer` parameter of
//!   `HistoryBackendForJourneysSync`.
//! - `HistoryBackend` and `HistoryDatabase` are not ported. They are the
//!   parameters of `HistoryDBTask`.
//! - The `DCHECK` checks, the `DEBUG_ALIAS` and the memory estimator's trace
//!   code. `URLRow::estimate_memory_usage` counts the spec of the URL and the
//!   title's buffer, with the sizes of the C++ estimator for a string that is
//!   not short. Rust strings have no short string optimization, so the title
//!   is never counted as zero.
//! - `friend class HistoryBackend` in `URLResult`.
//! - `base::FilePath`. The history file names are `&str`.
//!
//! ## Tests not ported
//!
//! None of the TESTs of the slice is left out. The C++ tests of the slice are
//! `url_row_unittest.cc`, `url_utils_unittest.cc`,
//! `bookmark_features_unittest.cc`, `content_settings_constraints_unittest.cc`
//! and `network_ui_data_unittest.cc`. Their tests are in the `tests` modules
//! of the files they test.
//!
//! Some C++ assertions check a moved-from object. A Rust move consumes the
//! source, so those assertions cannot be written. They are left out in
//! `VisitContentAnnotationsMoveSemantics` and
//! `URLResultSetContentAnnotationsMove`, which check that the source
//! containers are empty after a move. The other assertions of those two tests
//! are kept, as `visit_content_annotations_are_moved_whole` and
//! `url_result_set_content_annotations_move`. `ContentSettingConstraintsTest.MoveCtor`
//! has no moved-from assertion in C++, so it is ported in full as `move_ctor`.
//!
//! The bookmark test helper `InitFeaturesForBookmarkTestEncryptionStage` is in
//! `components/bookmarks/test/bookmark_test_with_encryption_stages.cc`, outside
//! this slice. Its body is rewritten in the test module of `bookmark_features`.
//!
//! ## Differences from the C++
//!
//! - Feature state is read from a `FeatureList` that the caller passes in.
//!   There is no global list.
//! - The public suffix list that `SchemefulSite` uses is a `graph` parameter of
//!   `VisitedLink::maybe_create_self_link` and `create_pseudo_partitioned_link`,
//!   since there is no global list.
//! - `ContentSettingConstraints::ContentSettingConstraints()` takes
//!   `base::Time::Now()`. Here it is [`content_settings_constraints::ContentSettingConstraints::new_now`],
//!   which takes a clock.
//! - `URLResult` holds a `URLRow` and dereferences to it, instead of deriving
//!   from it.
//! - Titles and search terms are `Vec<u16>`, as `std::u16string`. Other
//!   `std::string` fields are `String` (UTF-8). Data read from the database
//!   that is not UTF-8 must be converted by the caller before it reaches these
//!   fields.
//! - `base::WriteJson` is `Value::to_json`, which sorts the keys. Doubles use
//!   Rust's shortest form.
//! - `bookmarks::GetBookmarkEncryptionStage` panics on an unknown stage name,
//!   as the C++ `CHECK` in `at()` does.
//! - `base::FeatureParam<std::string>` is `FeatureParam<&'static str>`, read
//!   with `get_string`.
//! - `ContentSettingsTypeHash` is `hash`, a method. The C++ functor is
//!   `operator()`.
//! - `VisitContentAnnotationFlag` is three `u64` constants, since the enum is
//!   only a set of bits.
//! - `ProtoDatabase`'s overloads that differ by their arguments have the name
//!   of the extra argument as a suffix, `_with_filter_and_options`.
//! - `InputContext` is not reference counted. Callers that share it use `Rc`.
//! - `operator<<` of `InputContext` is the `Display` impl, which writes the
//!   JSON of `to_debug_value()`.
//! - `CreateSimpleOptions()` caches `SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()`
//!   in a static on the first call. `create_simple_options` takes the value as
//!   a parameter, and the caller passes the same value each time.
//! - `ProtoDatabase` keys and serialized values are `Vec<u8>` and `&[u8]`,
//!   because C++ `std::string` can hold any bytes. The entry type `T` is
//!   generic, so the caller decides what the stored values are.
//! - `GetBookmarkEncryptionStageNameForTesting` returns `None` for
//!   `kDisabled`, which has no name in the map. The C++ reaches `NOTREACHED()`.

pub mod bookmark_features;
pub mod bookmark_uuids;
pub mod content_settings_constraints;
pub mod content_settings_features;
pub mod content_settings_types;
pub mod features;
pub mod fresnel_pref_names;
pub mod history_backend_client;
pub mod history_constants;
pub mod history_db_task;
pub mod input_context;
pub mod journeys;
pub mod keyword_id;
pub mod network_ui_data;
pub mod proto_database;
pub mod text_message_suppression_state;
pub mod top_sites_constants;
pub mod url_row;
pub mod url_utils;
pub mod visited_link;
