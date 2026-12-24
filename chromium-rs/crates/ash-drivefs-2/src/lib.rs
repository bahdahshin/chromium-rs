// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the DriveFS search and bulk pinning code in
//! `chromeos/ash/components/drivefs/`.
//!
//! C++ files covered:
//!
//! - `drivefs_search.cc` and `drivefs_search.h` ([`search`])
//! - `drivefs_search_query.cc` and `drivefs_search_query.h` ([`search_query`])
//! - `drivefs_search_query_delegate.cc` and `drivefs_search_query_delegate.h`
//!   ([`search_query_delegate`])
//! - `drivefs_pinning_manager.cc` and `drivefs_pinning_manager.h`
//!   ([`pinning_manager`], [`pinning_types`])
//!
//! The mojom types that these files use are in [`mojom`], with only the fields
//! that the ports read or write. [`file_error`] and [`file_path`] stand in for
//! `components/drive/file_errors.h` and `base::FilePath`.
//!
//! ## Not ported
//!
//! - `drivefs_pinning_manager.h` and `drivefs_pinning_manager.cc`: the
//!   connections to DriveFS (mojo), `SpacedClient`, `UserDataAuthClient` and
//!   `PowerManagerClient` are not ported. The manager does not call them. It
//!   queues a [`pinning_manager::Command`] for each call, and the host sends
//!   the answer back through the `reply_*` methods, `fire_timer`, or the event
//!   methods such as `on_low_disk_space` and `on_battery_saver_mode_changed`.
//! - `drivefs_pinning_manager.cc`: the logging (`LOG`, `VLOG`, `DLOG`) and the
//!   `Quote` and `operator<<` helpers that only format log text. The text forms
//!   that are part of the API are ported: `ToString(Stage)` is
//!   [`pinning_types::stage_to_string`], `ToString(TimeDelta)` is
//!   [`pinning_types::time_delta_to_string`], and `operator<<(HumanReadableSize)`
//!   is [`pinning_types::human_readable_size`].
//! - `drivefs_pinning_manager.cc`: `Percentage`, used only for log text.
//! - `drivefs_pinning_manager.cc`: the `Observer` destructor check
//!   (`CHECK(!IsInObserverList())`). Observers are `Rc` handles, and nothing
//!   is checked when one is dropped.
//! - `drivefs_pinning_manager.h`: `SetDriveFsHost`, `SetSpaceGetter`,
//!   `GetWeakPtr`, and `CountPinnedFiles`, which is debug-only. The host does
//!   the wiring that `SetDriveFsHost` does, and the space getter is a command.
//! - `drivefs_pinning_manager.h`: `ElapsedTimer` and `base::Time::Now()`. The
//!   manager reads the time from the `Clock` it is given.
//! - `file_manager/speedometer.cc`, which is not in this slice. The manager
//!   takes a [`pinning_types::Speedometer`] trait instead.
//! - `drivefs_search_query_delegate.cc`: its only code is the destructor, which
//!   has nothing to do in Rust.
//! - `drivefs_pinning_manager.cc`: the `~PinningManager` destructor is ported as
//!   `Drop`, which calls `stop`.
//!
//! ## Tests not ported
//!
//! - `drivefs_pinning_manager_unittest.cc`: 36 of the 37 tests are ported in
//!   `pinning_manager::tests`. The C++ `IsUntrackedPath` test has an empty
//!   body, so it is ported as an empty test. Its checks on `Stage(-1)` and
//!   `Stage(-2)` in the `Stage` test, on `FileChange` type -1 in
//!   `OnFilesChanged`, on `FileMetadata` type -1 in `HandleQueryItem`, and on
//!   `DriveError` type -1 in `OnError` are not ported, because those values
//!   are not in the Rust enums.
//! - The `ShortcutDetails.target_path` field is not ported. The C++ code does
//!   not use it for any decision.
//!
//! The search tests are ported. `drivefs_search_query_unittest.cc` has 20 tests
//! and `drivefs_search_unittest.cc` has 7. Each is in the test module of the
//! file it covers, with the same name in snake case.
//!
//! ## Differences from the C++
//!
//! - The pinning manager is a state machine that does no I/O. Each request to
//!   DriveFS, to the free-space daemon, or to a timer is a [`pinning_manager::Command`].
//!   The host performs it and reports the answer back. Callbacks bound to a
//!   weak pointer in C++ become replies that carry an `epoch`. `complete` moves
//!   the epoch on, which drops replies and timers from before, as
//!   `InvalidateWeakPtrs` does.
//! - Search queries hold their delegate with `Weak`, as the C++ holds a
//!   `WeakPtr`. A [`search_query::PageReply`] that is dropped without being run
//!   runs its callback with `FileError::Abort`, as
//!   `WrapCallbackWithDefaultInvokeIfNotRun` does.
//! - [`search::DriveFsSearch`] and the queries share their state through `Rc` and
//!   `RefCell`, not through raw pointers. Each borrow ends before a callback to
//!   the caller runs, so a callback may start a new query.
//! - The files to pin are kept in a `BTreeSet`, and the files being tracked in
//!   a `BTreeMap`, which orders them by ID. C++ uses `unordered_set` and
//!   `unordered_map`, whose order is not specified, so the order in which files
//!   are pinned is not the same.
//! - `DCHECK` checks are not ported. They assert invariants that the code keeps.
//!   Where a `DCHECK` guards an item that is not tracked (for example,
//!   `PinSomeFiles`), the port skips the item.
//! - A `GetMetadata` reply with `FILE_ERROR_OK` but no metadata is treated as
//!   an error, since there is no value to read.
//! - Integer sums use wrapping arithmetic, so that no value panics in safe
//!   Rust.
//! - Histograms are recorded to a [`chromium_base::metrics::Histograms`] with
//!   the same names. A boolean is recorded as 0 or 1, a time in milliseconds,
//!   and an enum as its value.
//! - [`file_path::FilePath`] is a simple `/`-separated path. It has none of the
//!   Windows path handling of `base::FilePath`.
//! - [`mojom::QueryParameters`], [`mojom::FileMetadata`] and the other mojom
//!   structs hold only the fields that these files use. For example,
//!   `QueryParameters` has no `available_offline` field, so `MatchQuery`'s
//!   `available_offline` check has no counterpart in the tests.
//! - [`search_query::DriveFsSearchQuery`] handles one query at a time, and each
//!   call to `get_next_page` has its own callback. The C++ `mojo::Remote` is
//!   replaced by the [`search_query::SearchQueryRemote`] trait.
//!
//! The search tests include one extra test, `disconnected_start_fails_at_once`,
//! which is not in the C++.

pub mod file_error;
pub mod file_path;
pub mod mojom;
pub mod pinning_manager;
pub mod pinning_types;
pub mod search;
pub mod search_query;
pub mod search_query_delegate;
