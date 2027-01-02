// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of the slice `content-common-s1`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `content/common/content_constants_internal.h`: [`content_constants_internal`].
//! - `content/common/in_process_child_thread_params.h` and `.cc`: [`in_process_child_thread_params`].
//! - `content/common/input/synthetic_gesture_params.h` and `.cc`: [`synthetic_gesture_params`].
//! - `content/common/input/synthetic_gesture_target.h`: [`synthetic_gesture_target`].
//! - `content/common/input/synthetic_gesture.h` and `.cc`: [`synthetic_gesture`].
//! - `content/common/lazy_shared_url_loader_factory.h` and `.cc`: [`lazy_shared_url_loader_factory`].
//! - `content/common/memory_coordinator/mojom/memory_consumer_traits_mojom_traits.h`:
//!   [`memory_consumer_traits_mojom_traits`].
//! - `content/common/process_priority_tracker.h` and `.cc`: [`process_priority_tracker`].
//! - `content/common/shared_file_util.h` and `.cc`: [`shared_file_util`].
//! - `ash/quick_pair/common/protocol.h` and `.cc`: [`quick_pair_protocol`].
//! - `ash/quick_pair/common/device.h` and `.cc`: [`quick_pair_device`].
//! - `ash/quick_pair/common/fast_pair/fast_pair_service_data_creator.h` and `.cc`:
//!   [`quick_pair_fast_pair_service_data_creator`].
//! - `ash/quick_pair/common/quick_pair_browser_delegate.h` and `.cc`: [`quick_pair_browser_delegate`].
//! - `ash/quick_pair/ui/actions.h` and `.cc`: [`quick_pair_actions`].
//! - `ash/wm/overview/overview_types.h`: [`overview_types`].
//! - `ash/wm/workspace/magnetism_matcher.h` and `.cc`: [`magnetism_matcher`].
//!
//! ## Not ported
//!
//! - The Android branch of `SyntheticGestureParams::IsGestureSourceTypeSupported`,
//!   and its branch without Aura. Linux and ChromeOS use Aura, so only that
//!   branch is kept.
//! - The Android `kJavaHeap` value of `MemoryType`, and the Android branches of
//!   the memory consumer mojom traits.
//! - Logging (`LOG`, `DLOG`, `VLOG_IS_ON`). `Device::describe` takes the verbose
//!   choice as a parameter instead.
//! - `CHECK_OP`-style sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `RunsTasksInCurrentSequence` on the worker). The objects here are not
//!   `Send`, so they stay on the thread that owns them.
//!
//! ## Tests not ported
//!
//! All `TEST` and `TEST_F` of `ash/quick_pair/common/device_unittest.cc`,
//! `ash/wm/workspace/magnetism_matcher_unittest.cc` and
//! `content/common/process_priority_tracker_unittest.cc` are ported. No other
//! file of the slice has a unit test in the source tree.
//!
//! ## Differences from the C++
//!
//! - Objects that C++ shares with `scoped_refptr` or `WeakPtr` are `Rc` and
//!   `Weak`. Objects that are set through a setter are `&mut self` methods on a
//!   value that the owner holds.
//! - Singletons are `thread_local`s: `ProcessPriorityTracker::get_instance`,
//!   and the current default task runner of `lazy_shared_url_loader_factory`.
//!   `QuickPairBrowserDelegate` keeps its instances in a
//!   `QuickPairBrowserDelegateSlot` that the owner holds.
//! - `base::HexStringToBytes` is used in `fast_pair_service_data_creator`
//!   with its partial output: the bytes before the first invalid pair are kept,
//!   and the result of the C++ is ignored there.
//! - `MagnetismMatcher` works in `i64` when it measures the distance between two
//!   coordinates, so that no integer overflows.
//! - `MagnetismMatcher::should_attach` returns a `bool` and writes the matched
//!   edge through a `&mut MatchedEdge`, as the C++ does.
//! - Each `DCHECK` is a `debug_assert!`. A `CHECK` is an `assert!` with a
//!   `# Panics` note. `NOTREACHED()` is `unreachable!`.
//! - `SyntheticGestureParams` is a trait. The typed template
//!   `SyntheticGestureBase<ParamType>` is the accessor `params_as` of
//!   `SyntheticGestureState`.
//! - `LazySharedURLLoaderFactory` implements `URLLoaderFactory` with the mojom
//!   `URLRequest` argument, because the `SharedURLLoaderFactory` trait of
//!   `services-network-s1` has that signature. It is created from a
//!   `PendingSharedURLLoaderFactory` by `create_factory`, which takes the worker
//!   from the thread's current default task runner, as `GetCurrentDefault()`
//!   does.
//! - The `CloneOnMainThread` body of the C++ is the task that
//!   `trigger_main_thread_clone` posts to the main thread.
//! - The `GestureSourceType`, `InputEventPattern` and `MemoryType` enums of the
//!   mojom files, and `base::MemoryConsumerTraits` with its 15 enums, are
//!   defined in this crate with the values of their sources. No crate of the
//!   tree has them.
//! - `ProcessPriority` is `base::Process::Priority`, with the values of
//!   `base/process/process.h`, defined in this crate.
//! - `ContentConstantsInternal` takes the build flags `ENABLE_DAV1D_DECODER` and
//!   `ENABLE_JXL_DECODER` as arguments of the two Accept header functions.
//! - `SharedFileSwitchValueBuilder` and `ParseSharedFileSwitchValue` are
//!   complete. The descriptor operations of `GlobalDescriptors` and
//!   `FileDescriptorStore` are the trait `SharedFileDescriptors`. An entry whose
//!   descriptor id plus `BASE_DESCRIPTOR` overflows is skipped. A shared-files
//!   switch value that is not ASCII is read as empty, as `GetSwitchValueASCII`
//!   does.
//! - `QuickPairBrowserDelegate` has associated types for the image fetcher,
//!   preferences and Quick Pair service receiver, because no crate of the tree
//!   has them.
//! - `ui/actions` and `overview_types` are enums with the same values.

pub mod content_constants_internal;
pub mod in_process_child_thread_params;
pub mod lazy_shared_url_loader_factory;
pub mod magnetism_matcher;
pub mod memory_consumer_traits_mojom_traits;
pub mod overview_types;
pub mod process_priority_tracker;
pub mod quick_pair_actions;
pub mod quick_pair_browser_delegate;
pub mod quick_pair_device;
pub mod quick_pair_fast_pair_service_data_creator;
pub mod quick_pair_protocol;
pub mod shared_file_util;
pub mod synthetic_gesture;
pub mod synthetic_gesture_params;
pub mod synthetic_gesture_target;
