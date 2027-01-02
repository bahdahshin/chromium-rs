// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/offline_pages/core`, the
//! `components/system_cpu`, `components/keyed_service/core`,
//! `components/storage_monitor`, `components/renderer_context_menu`,
//! `components/memory_system` and `components/sync_preferences` code, and the
//! `components/favicon/core/favicon_types.h` types that the offline pages
//! headers use.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/offline_pages/core/background/offliner.h` and `offliner.cc`
//!   as [`offliner`]
//! - `components/offline_pages/core/background/offliner_policy.h` as
//!   [`offliner_policy`]
//! - `components/offline_pages/core/client_id.h` and `client_id.cc` as
//!   [`client_id`]
//! - `components/offline_pages/core/offline_clock.h` and `offline_clock.cc` as
//!   [`offline_clock`]
//! - `components/offline_pages/core/offline_page_feature.h` and
//!   `offline_page_feature.cc` as [`offline_page_feature`]
//! - `components/offline_pages/core/offline_page_item.h` and
//!   `offline_page_item.cc` as [`offline_page_item`]
//! - `components/offline_pages/core/offline_store_utils.h` and
//!   `offline_store_utils.cc` as [`offline_store_utils`]
//! - `components/offline_pages/core/offline_page_visuals.h` and
//!   `offline_page_visuals.cc` as [`offline_page_visuals`]
//! - `components/offline_pages/core/offline_page_types.h` as
//!   [`offline_page_types`]
//! - `components/offline_pages/core/offline_store_types.h` as
//!   [`offline_store_types`]
//! - `components/offline_pages/core/request_header/offline_page_header.h` and
//!   `offline_page_header.cc` as [`offline_page_header`]
//! - `components/favicon/core/favicon_types.h` and `favicon_types.cc` as
//!   [`favicon_types`]
//! - `components/sync_preferences/syncable_prefs_database.h` and `.cc` as
//!   [`syncable_prefs_database`]
//! - `components/memory_system/allocation_trace_recorder_statistics_reporter.h`
//!   and `.cc` as [`allocation_trace_recorder_statistics_reporter`]
//! - `components/keyed_service/core/refcounted_keyed_service.h` and `.cc` as
//!   [`refcounted_keyed_service`]
//! - `components/keyed_service/core/simple_key_map.h` and `.cc` as
//!   [`simple_key_map`]
//! - `components/storage_monitor/mtab_watcher_linux.h` and `.cc` as
//!   [`mtab_watcher_linux`]
//! - `components/renderer_context_menu/context_menu_delegate.h` and `.cc` as
//!   [`context_menu_delegate`]
//! - `components/renderer_context_menu/render_view_context_menu_proxy.h` as
//!   [`render_view_context_menu_proxy`]
//! - `components/system_cpu/core_times.h` and `core_times.cc` as [`core_times`]
//!
//! ## Not ported
//!
//! - `offline_page_feature.h` declares `kBackgroundLoaderForDownloadsFeature`,
//!   `kOnTheFlyMhtmlHashComputationFeature` and
//!   `GetPrefetchingOfflinePagesExperimentTag()`. None of them is defined in
//!   `offline_page_feature.cc` or in the source tree that this port reads, so
//!   they are not here.
//! - `offline_page_header.h` declares `kOfflinePageHeaderReasonValueFromFileUrlIntent`
//!   and `kOfflinePageHeaderReasonValueFromContentUrlIntent`. The `.cc` defines
//!   the same values under other names, and the declarations are not used.
//!   The values are in [`offline_page_header`].
//! - `operator<<` for `Offliner::RequestStatus`, `OfflinePageItem` and
//!   `OfflinePageVisuals` are defined in test utilities of another slice. The
//!   text that the visuals print is the `Display` of [`offline_page_visuals`].
//!   `ClientId` has a `Display` too.
//! - `LOG` and `DCHECK` messages of the C++ are not ported. The checks are
//!   `assert!` and `debug_assert!`, and the text of a failed check is not
//!   logged.
//! - `ScopedBlockingCall`, sequence checkers and `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   are not ported. The single owner of the object is the sequence.
//! - `AllocationTraceRecorder` is the trait of [`allocation_trace_recorder_statistics_reporter`].
//!   Its real implementation is in another slice.
//! - `ContextMenuDelegate::BuildMenu` and `ShowMenu` are pure virtual in the
//!   C++. Their implementations are in the embedder and are not here.
//!
//! ## Tests not ported
//!
//! - `components/offline_pages/core/offline_page_visuals_unittest.cc`: all four
//!   tests are ported in [`offline_page_visuals`].
//! - `components/offline_pages/core/request_header/offline_page_header_unittest.cc`:
//!   the three tests are ported in [`offline_page_header`].
//! - `components/system_cpu/core_times_unittest.cc`: the four tests are ported
//!   in [`core_times`].
//!
//! ## Differences from the C++
//!
//! - The feature list and the command line are passed to the functions that
//!   read them. In C++ they are process globals.
//! - The offline clock ([`offline_clock`]) is per thread. In C++ it is a
//!   process global.
//! - `base::FilePath` is a `PathBuf`, and the bytes of a path are kept as they
//!   are in [`offline_store_utils`]. `std::u16string` is `Vec<u16>`.
//!   `std::string` that holds binary data is `Vec<u8>`: the digest of an
//!   offline page, the header `id` and the thumbnail and favicon data. Other
//!   `std::string` values are `String`, because the offline pages store keeps
//!   them as text: the client ids, the request origin, the snippet and the
//!   attribution.
//! - URLs are `GURL` of `url-s2`. The `GURL` of an intent URL in the header is
//!   parsed by the `url-parse-s1` parser, as in C++.
//! - The `base::debug::tracer` recorder is a trait. The reporter's timer is a
//!   task of the [`chromium_base::task::TaskQueue`] that the caller gives, not
//!   a thread-pool sequence, and its log lines go to a sink.
//! - `SimpleKeyMap` keys browser contexts and factory keys by identity numbers
//!   given by the caller, not by pointers.
//! - The mount point map of `MtabWatcherLinux` is a `BTreeMap` of `PathBuf`s,
//!   which are ordered by their components. The C++ `std::map` of `FilePath`s
//!   is ordered by the bytes of the path, so the two may iterate in another
//!   order.
//! - `MtabWatcherLinux` reads the mount table and watches the file through the
//!   traits [`mtab_watcher_linux::MountTableReader`] and
//!   [`mtab_watcher_linux::FilePathWatcher`]. The real `setmntent` and
//!   `FilePathWatcher` calls are the caller's.
//! - `ContextMenuDelegate`'s constructor is
//!   [`context_menu_delegate::ContextMenuDelegateBase::attach`], because the
//!   delegate must already be in an `Rc` to be registered.

pub mod allocation_trace_recorder_statistics_reporter;
pub mod client_id;
pub mod context_menu_delegate;
pub mod core_times;
pub mod favicon_types;
pub mod mtab_watcher_linux;
pub mod offline_clock;
pub mod offline_page_feature;
pub mod offline_page_header;
pub mod offline_page_item;
pub mod offline_page_types;
pub mod offline_page_visuals;
pub mod offline_store_types;
pub mod offline_store_utils;
pub mod offliner;
pub mod offliner_policy;
pub mod refcounted_keyed_service;
pub mod render_view_context_menu_proxy;
pub mod simple_key_map;
pub mod syncable_prefs_database;
