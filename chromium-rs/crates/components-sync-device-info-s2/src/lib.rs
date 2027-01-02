// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/sync_device_info`, with the
//! files of `components/` that no other crate of this slice has.
//!
//! Every C++ file of this slice is ported, with its unit tests, except the
//! ones listed under "Tests not ported" below.
//!
//! ## State
//!
//! This crate has not been accepted, because the observer of the user event
//! controller borrows the sync service again when the service notifies it,
//! which fails while the service is already borrowed.
//!
//! ## C++ files covered
//!
//! - `components/webapps/common/manifest_id.h` and `.cc`: [`manifest_id`]
//! - `components/favicon/core/favicon_url.h` and `.cc`: [`favicon_url`]
//! - `components/favicon/content/favicon_url_util.h` and `.cc`:
//!   [`favicon_url_util`]
//! - `components/on_device_translation/service/file_operation_proxy_impl.h`
//!   and `.cc`: [`file_operation_proxy_impl`]
//! - `components/no_state_prefetch/browser/no_state_prefetch_history.h` and
//!   `.cc`: [`no_state_prefetch_history`]
//! - `components/viz/common/resources/peak_gpu_memory_tracker_util.h` and
//!   `.cc`: [`peak_gpu_memory_tracker_util`]
//! - `components/viz/service/frame_sinks/begin_frame_tracker.h` and `.cc`:
//!   [`begin_frame_tracker`]
//! - `components/input/tap_suppression_controller.h` and `.cc`:
//!   [`tap_suppression_controller`]
//! - `components/sync_device_info/device_info_util.h` and `.cc`:
//!   [`device_info_util`]
//! - `components/sync_device_info/device_info_sync_client.h` and `.cc`:
//!   [`device_info_sync_client`]
//! - `components/sync_device_info/device_count_metrics_provider.h` and `.cc`:
//!   [`device_count_metrics_provider`]
//! - `components/sync_device_info/device_info_prefs.h` and `.cc`:
//!   [`device_info_prefs`]
//! - `components/sync_device_info/device_name_util.h` and `.cc`:
//!   [`device_name_util`]
//! - `components/sync_user_events/user_event_data_type_controller.h` and `.cc`:
//!   [`user_event_data_type_controller`]
//! - `components/ukm/singular_ukm_entry.h` and `.cc`: [`singular_ukm_entry`]
//! - `components/update_client/patch/patch_impl.h` and `.cc`: [`patch_impl`]
//! - `components/guest_contents/browser/guest_contents_handle.h` and `.cc`:
//!   [`guest_contents_handle`]
//! - `components/visibility_timer/visibility_timer_tab_helper.h` and `.cc`:
//!   [`visibility_timer_tab_helper`]
//!
//! ## Tests not ported
//!
//! - `components/ukm/singular_ukm_entry_unittest.cc`: the test
//!   `MultithreadedInterface` is not ported. The test records from another
//!   thread, and `services-network-s8` keeps its UKM recorder thread-local, so
//!   the recorder that the interface uses here is not the process-wide one of
//!   the C++. The test can be ported once that crate keeps one recorder for the
//!   whole process. `InterfaceReceivesEntryFromBuilder` is ported.
//!
//! The tests of the other ported files are all ported, including
//! `device_name_util` (43 tests), `device_info_prefs` (4), `patch_impl` (6),
//! `device_count_metrics_provider` (5), `visibility_timer_tab_helper` (2) and
//! `guest_contents_handle` (6). The tests of `manifest_id`,
//! `tap_suppression_controller` (five tests), `no_state_prefetch_history`
//! (`GetAsValue`), `file_operation_proxy_impl` (thirteen tests, without the
//! mojo pipe), `peak_gpu_memory_tracker_util` (`NextSequenceNumber`,
//! `SequenceNumberGeneratorZero` and `SequenceNumberGeneratorIntMax`, each for
//! both locations), `begin_frame_tracker` (`Throttle`, `Stop` and
//! `AllowDroppedAcks`) and `device_info_util` (six tests) are ported as well.
//!
//! ## Differences from the C++
//!
//! - `favicon_url_util`: the Blink mojom `FaviconURL` is not in the crates, so
//!   [`favicon_url_util::ContentFaviconUrl`] stores its three fields, and
//!   [`favicon_url_util::ContentFaviconIconType`] stands for
//!   `blink::mojom::FaviconIconType`.
//! - `peak_gpu_memory_tracker_util`: the two generators are `AtomicU32` statics,
//!   one per process, as in C++. The tests take a lock, because the generators
//!   are shared, and they use fixed start values where the C++ test uses
//!   `base::RandIntInclusive`.
//! - `begin_frame_tracker`: `CreateBeginFrameArgsForTesting` is not in the
//!   crates, so the tests set `frame_id` on a default `BeginFrameArgs`. The
//!   tracker reads only `frame_id`.
//! - `tap_suppression_controller`: the virtual `Now()` is a closure given to
//!   [`tap_suppression_controller::TapSuppressionController::with_now`]. The
//!   default, `TapSuppressionController::new`, uses a monotonic clock that
//!   starts when it is first read.
//! - `no_state_prefetch_history`: `Entry::origin` is the raw `Origin` value,
//!   since the default `ORIGIN_MAX` is not a live origin. The `end_time` of the
//!   list is the string of milliseconds since the Unix epoch, as in C++.
//! - `file_operation_proxy_impl`: the mojo interface is not in the crates, so
//!   the methods take the callbacks directly. `mojo::ReportBadMessage` is the
//!   [`file_operation_proxy_impl::BadMessageReporter`] trait. The
//!   `SequencedTaskRunner` is not kept, since no method of the C++ uses it. The
//!   C++ `base::File` is `Option<std::fs::File>`, where `None` is an invalid
//!   file.
//! - `device_info_util`: the C++ `base::Time::Now()` is not in chromium-base,
//!   so the tests use a fixed time, where the C++ test uses the real clock.
//!   The C++ `DCHECK` in `TagToCacheGuid` is not kept, and the cut is the same
//!   as in C++, except that a cut through a character gives the empty string.
//! - `device_info_sync_client`: the abstract class is a trait. Its one
//!   non-pure method is a default method.
//! - `device_name_util`: `l10n_util` and the ICU title-case function are not in
//!   the crates. [`device_name_util::DeviceNameServices`] gives the localized
//!   strings and the title case. The tests use English strings from
//!   `sync_ui_strings.grdp`, and a simplified title case, so they check the
//!   logic and not the exact ICU output. `GetDeviceDisplayNames` takes the
//!   `FeatureList` as an argument, where the C++ reads the global one, and a
//!   null entry of the list is `None`, which gives the empty name.
//! - `device_count_metrics_provider`: the trackers are given to a callback
//!   that visits them, and the histograms are given to the constructor, where
//!   C++ uses the global `UmaHistogram*` functions. The
//!   `DeviceInfoTracker::CountActiveDevicesByType()` counts are a list of
//!   pairs in [`device_count_metrics_provider::DeviceInfoTrackerCounts`].
//! - `device_info_prefs`: the `FeatureList` is an argument of
//!   `garbage_collect_expired_cache_guids`. The test preference store is a copy
//!   of the one of `components-metrics-s1`, because its module is private.
//! - `singular_ukm_entry`: the mojo pipe is replaced by a direct
//!   `Box<dyn SingularUkmInterface>`. The entry is submitted synchronously when
//!   the interface is dropped, where C++ sends it over the pipe. The thread
//!   check is a `debug_assert`. The trait [`singular_ukm_entry::SingularEntry`]
//!   stands for the C++ template parameter's `Builder` and `TakeEntry`.
//! - `patch_impl`: `PatchService` stands for the `viz::patch` functions, which
//!   take mojo files. The invalid `base::File` is `Option<std::fs::File>`, and
//!   the error callback is posted to the `TaskQueue` as in C++.
//! - `guest_contents_handle`: the WebContents operations are the trait
//!   [`guest_contents_handle::GuestWebContents`]. The `CHECK`s of
//!   `AttachToOuterWebContents` return [`guest_contents_handle::AttachError`].
//!   The handle is found by a thread-local map of weak references, so
//!   `GuestContentsHandle::FromID` cannot be given an empty token. The
//!   `WebContentsObserver` is called as `web_contents_destroyed`.
//! - `visibility_timer_tab_helper`: the `WebContentsObserver` is called as
//!   [`visibility_timer_tab_helper::VisibilityTimerTabHelper::on_visibility_changed`].
//!   The timers are `TaskQueue` tasks, so `base::Location` is not kept. The
//!   [`visibility_timer_tab_helper::VisibilitySource`] trait is the part of the
//!   WebContents that the helper reads, and it has a blanket implementation for
//!   every `WebContents`.
//! - `user_event_data_type_controller`: the C++ subclass of `DataTypeController`
//!   is a struct that holds one and dereferences to it. The constructor takes
//!   the service as `Rc<RefCell<dyn SyncService>>`, so that the controller can
//!   call `DataTypePreconditionChanged`, which takes `&mut self`. It registers
//!   a small observer that holds a `Weak` reference to the controller, and the
//!   destructor removes it. The constructor returns an `Rc`.

pub mod begin_frame_tracker;
pub mod device_count_metrics_provider;
pub mod device_info_prefs;
pub mod device_info_sync_client;
pub mod device_info_util;
pub mod device_name_util;
pub mod favicon_url;
pub mod favicon_url_util;
pub mod file_operation_proxy_impl;
pub mod guest_contents_handle;
pub mod manifest_id;
pub mod no_state_prefetch_history;
pub mod patch_impl;
pub mod peak_gpu_memory_tracker_util;
pub mod singular_ukm_entry;
pub mod tap_suppression_controller;
pub mod user_event_data_type_controller;
pub mod visibility_timer_tab_helper;
