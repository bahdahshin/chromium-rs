// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of this slice:
//!
//! - `components/discardable_memory/common/discardable_shared_memory_heap.{h,cc}`
//!   in [`discardable_shared_memory_heap`].
//! - `components/stream_transport/internal/probe_payload.{h,cc}` in
//!   [`probe_payload`], with the messages of `transport_messages.proto` in
//!   [`transport_messages`].
//! - `components/ssl_errors/error_info.{h,cc}` in [`error_info`].
//! - `components/compose/core/browser/compose_features.{h,cc}` in
//!   [`compose_features`].
//! - `components/compose/core/browser/compose_utils.{h,cc}` in [`compose_utils`].
//! - `components/compose/core/browser/config.{h,cc}` in [`config`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of the listed files is ported. The string resources
//! (`IDS_...`) are the [`error_info::StringId`] enum, and their text comes from
//! [`error_info::ErrorInfoEnvironment`]. The message formatter (ICU) and the
//! clock are behind the same trait, as is the build flag
//! `CHROME_ROOT_STORE_SUPPORTED`, which both of its branches use.
//!
//! The shared memory itself (`base::DiscardableSharedMemory`, with its mapping,
//! locking and purging) and the trace classes (`ProcessMemoryDump`,
//! `MemoryAllocatorDump`) are not in the tree. The heap calls them through the
//! traits [`discardable_shared_memory_heap::DiscardableSharedMemory`] and
//! [`discardable_shared_memory_heap::ProcessMemoryDump`].
//! `base::GetPageSize()` is passed to [`DiscardableSharedMemoryHeap::new`].
//!
//! The generated `browser_actuator::TransportProbe` messages are not in the
//! tree: [`transport_messages`] gives the fields of the `.proto` file that the
//! probe uses.
//!
//! The `perftest.cc` file of the heap is not in this slice.
//!
//! ## Tests not ported
//!
//! Every `TEST` of the unit test files of the slice is ported:
//!
//! - `discardable_shared_memory_heap_unittest.cc`: `Basic`, `SplitAndMerge`,
//!   `MergeSingleBlockSpan`, `Grow`, `ReleaseFreeMemory`,
//!   `ReleasePurgedMemory`, `Slack`, `DeletedCallback`,
//!   `CreateMemoryAllocatorDumpTest`, `OnMemoryDumpTest` and
//!   `DetailedDumpsDontContainRedundantData`. They are in
//!   `discardable_shared_memory_heap/tests.rs`.
//! - `probe_payload_unittest.cc`: all nine tests, in [`probe_payload`].
//! - `config_unittest.cc`: all six tests, in [`config`].
//!
//! `error_info.cc` and `compose_features.cc` have no unit test file. The tests
//! of [`error_info`] and [`compose_features`] are written for this port. They
//! check some of the C++ switch mappings, the enum numbers, and the names and
//! defaults of the features, but not every case.
//!
//! ## Differences from the C++
//!
//! - Heap: a span is shared by the caller and the heap, as the C++ raw pointers
//!   are. Its state is behind an `Rc<RefCell<..>>`. The free lists are ordered
//!   maps by a sequence number, where C++ has intrusive lists. The most recently
//!   appended span is still the first one taken. A span with released memory
//!   reports `None` for `shared_memory()`, and its `memory()` is empty.
//! - Heap: sizes are `usize` byte counts, not `base::ByteSize`. The shared
//!   memory is kept in `Box<dyn DiscardableSharedMemory>`, and it has no
//!   `Unlock` or `Purge` methods. Those belong to the memory, not to the heap.
//! - Heap: `std::partition` in `ReleaseFreeMemory` and `ReleasePurgedMemory`
//!   keeps the order of the segments, which C++ does not promise.
//! - Heap: `CHECK` is an `assert!`, and its panics are documented. A `DCHECK`
//!   is a `debug_assert!`. The destructor releases the segments in `Drop`.
//! - Probe payloads: the strings are `&str` and `String`, as the proto fields
//!   are. A probe id or payload that is not UTF-8 cannot be represented. The
//!   errors are `String` messages.
//! - Error info: `CreateError` and `GetErrorsForCertStatus` take an
//!   [`error_info::ErrorInfoEnvironment`], and `GetErrorsForCertStatus` takes
//!   `Option<&mut Vec<ErrorInfo>>` for the optional output. The DNS names of a
//!   certificate come from [`error_info::ErrorCertificate`], which adds the one
//!   accessor that the certificate trait of the tree does not have. The host
//!   name is `GURL::get_host` as text; a canonical host is ASCII, so the
//!   conversion does not replace anything. `LEGACY_TLS` has no message in the C++
//!   switch, so it panics there too.
//! - Compose features: the features are `const` values of
//!   `chromium_base::feature::Feature`.
//! - Compose utils: the texts are byte slices, as `std::string` is.
//!   `TruncateUTF8ToByteSize` and `IsValidCharacter` are ported from base.
//! - Compose config: the configuration reads the parameters of a
//!   `FeatureList` that is passed in. `GetComposeConfig()` returns a copy of the
//!   thread-local configuration, which starts from an empty feature list, and
//!   `ResetConfigForTesting` takes the feature list. The positioning strategy
//!   is an `i32` newtype, because a parameter can hold a value that the enum
//!   does not name.

pub mod compose_features;
pub mod compose_utils;
pub mod config;
pub mod discardable_shared_memory_heap;
pub mod error_info;
pub mod probe_payload;
pub mod transport_messages;

pub use discardable_shared_memory_heap::DiscardableSharedMemoryHeap;
