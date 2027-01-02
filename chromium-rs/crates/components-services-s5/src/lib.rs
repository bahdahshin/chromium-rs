// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files:
//!
//! - `components/multistep_filter/core/annotation_index/annotation_index_conversion_util.{h,cc}`:
//!   [`annotation_index_conversion_util`].
//! - `components/multistep_filter/core/data_models/url_filter_suggestion.{h,cc}`:
//!   [`url_filter_suggestion`].
//! - `components/multistep_filter/core/verification/suggestion_application_result.{h,cc}`:
//!   [`suggestion_application_result`].
//! - `components/reporting/encryption/primitives.{h,cc}`: [`primitives`].
//! - `components/reporting/health/health_module_files.{h,cc}`: [`health_module_files`].
//! - `components/contextual_tasks/internal/gemini_thread_sync_bridge.{h,cc}`:
//!   [`gemini_thread_sync_bridge`].
//! - `components/reporting/util/refcounted_closure_list.{h,cc}`:
//!   [`refcounted_closure_list`].
//! - `components/services/app_service/public/cpp/app_capability_access_cache.{h,cc}`:
//!   [`app_capability_access_cache`].
//! - `components/services/app_service/public/cpp/capability_access_update.{h,cc}`:
//!   [`capability_access_update`].
//! - `components/services/storage/public/cpp/filesystem/strict_relative_path_mojom_traits.{h,cc}`:
//!   [`strict_relative_path_mojom_traits`].
//! - `components/services/storage/public/mojom/buckets/bucket_info_mojom_traits.{h,cc}`:
//!   [`bucket_info_mojom_traits`].
//! - `extensions/browser/image_sanitizer.{h,cc}`: [`image_sanitizer`].
//! - `extensions/browser/json_file_sanitizer.{h,cc}`: [`json_file_sanitizer`].
//! - `extensions/common/extension_paths.{h,cc}`: [`extension_paths`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Nothing that the C++ files of this crate define is left out. The
//!   `gemini_thread_sync_bridge` store is a trait of this crate, since the
//!   write batch of `components-sync-s5` has no methods. See that module.
//!
//! ## Tests not ported
//!
//! - All TESTs of `gemini_thread_sync_bridge_unittest.cc` are ported. The SHA-1
//!   of `ClientTagHash::FromUnhashed` in the fixture is the reference digest of
//!   `crypto_s1`.
//! - The tests of `image_sanitizer_unittest.cc` are ported, with a fake decoder
//!   and a fake encoder. The C++ tests decode real PNG files in an in-process
//!   data decoder. This crate has no data decoder, so a valid image is a file
//!   that starts with the PNG signature.
//!
//! ## Differences from the C++
//!
//! - Callbacks and sequences: `base::OnceCallback` and `WeakPtr` become boxed
//!   closures, `Rc`, and `Weak`. Tasks run on the runners that the caller
//!   gives, through the `TaskRunner` or `SequencedTaskRunner` traits. Nothing
//!   checks the sequence, as `SequenceChecker` is not ported.
//! - `RefCountedClosureList::new` returns an `Rc`. Its callbacks run when the
//!   last `Rc` is dropped, in the order they were registered. C++ posts
//!   the deletion to a sequence, which is not done here.
//! - `AppCapabilityAccessCache` keeps its observers as `Weak` references, in
//!   `ObserverList`. The `CHECK(!IsInObserverList())` of the observer's
//!   destructor is not ported, as a dropped observer is removed from the list.
//! - `LOG(ERROR)` and `DVLOG` calls are not ported. `DCHECK` and `CHECK`
//!   become `debug_assert!` and `assert!`.
//! - `BucketInfo` is read without a failure case. The generated Mojo code does
//!   the reads of the nested fields, and the mojom types have no error here.
//! - `annotation_index_conversion_util::to_filter_annotation` takes the UUID
//!   generator and the clock, in place of the global random UUID and
//!   `base::Time::Now()`. An identifier that is not a UUID gives `None`.
//! - In the tests, `base::Time::Now()` is replaced by fixed times. The
//!   `StorageKey` of the bucket test has the origin of its URL text, set by hand
//!   in place of `CreateFromStringForTesting`.
//! - `extension_paths` takes a `PathLookup` and a `PathProviderRegistry`, in
//!   place of `PathService`. Registration is guarded by a static flag.
//! - `primitives` holds the algorithms over a `Primitives` trait. The crypto
//!   backend is not in this crate.
//! - `health_module_files::create` takes the `Histograms` to record into, in
//!   place of the global histogram call.
//! - `image_sanitizer` takes the decoder as `Client::decode_image`, the PNG
//!   encoder as a closure, and the current runner as a parameter. See the
//!   module documentation.
//! - Paths are raw bytes, as `base::FilePath` is. The exception is the path of
//!   `strict_relative_path_mojom_traits`: its generated mojom type keeps the
//!   path as text, so a path that is not UTF-8 cannot reach `read`.
//! - `gemini_thread_sync_bridge`: the store calls back through a queue. Each
//!   result that the store gives is queued, and then the poster that the owner
//!   set with `set_store_results_poster` is called. The owner's poster posts a
//!   task to its `TaskQueue`, and the task runs `process_store_results` on the
//!   bridge, so a late answer reaches the observers without another call. The
//!   bridge also processes the queue when one of its methods that call the store returns. So no
//!   callback runs inside a store call. Without a poster, a late answer waits
//!   for the next bridge call. `ApplyDisableSyncChanges` replaces the queue, in
//!   place of `InvalidateWeakPtrs`, and keeps the poster. Its observers are
//!   `Weak` references to `RefCell`s. The fixture with the init specifics runs
//!   the store's answer after the observer is added, as the C++ `SetUp` does,
//!   and checks that the observer sees `OnGeminiThreadDataStoreLoaded` after
//!   the posted task has run, without any other call.
//! - `app_capability_access_cache` copies the (state, delta) pairs before it
//!   notifies the observers, so no `RefCell` borrow is held while an observer
//!   runs. The observers run in the same order.

pub mod annotation_index_conversion_util;
#[cfg(test)]
mod annotation_index_conversion_util_tests;
pub mod app_capability_access_cache;
#[cfg(test)]
mod app_capability_access_cache_tests;
pub mod bucket_info_mojom_traits;
#[cfg(test)]
mod bucket_info_mojom_traits_tests;
pub mod capability_access_update;
pub mod extension_paths;
#[cfg(test)]
mod extension_paths_tests;
pub mod gemini_thread_sync_bridge;
#[cfg(test)]
mod gemini_thread_sync_bridge_tests;
pub mod health_module_files;
#[cfg(test)]
mod health_module_files_tests;
pub mod image_sanitizer;
#[cfg(test)]
mod image_sanitizer_tests;
pub mod json_file_sanitizer;
#[cfg(test)]
mod json_file_sanitizer_tests;
pub mod primitives;
pub mod refcounted_closure_list;
#[cfg(test)]
mod refcounted_closure_list_tests;
pub mod strict_relative_path_mojom_traits;
pub mod suggestion_application_result;
pub mod url_filter_suggestion;
#[cfg(test)]
mod url_filter_suggestion_tests;
