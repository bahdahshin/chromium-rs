// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/dbus/utils`, `components/dbus/xdg` and of the
//! other C++ files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/dbus/utils/read_value.h`: [`read_value`], with the trait
//!   [`read_value::ReadFromMessage`].
//! - `components/dbus/utils/write_value.h`: [`write_value`], with the trait
//!   [`write_value::WriteToMessage`].
//! - `components/dbus/xdg/request.h`, `request.cc`: [`xdg_request`].
//! - `components/webrtc_logging/common/partial_circular_buffer.h`, `.cc`:
//!   [`partial_circular_buffer`].
//! - `components/on_device_translation/input_budget.h`, `.cc`:
//!   [`input_budget`].
//! - `components/cronet/cronet_upload_data_stream.h`, `.cc`:
//!   [`cronet_upload_data_stream`].
//! - `components/cronet/metrics_util.h`, `.cc`: [`cronet_metrics_util`].
//! - `components/prefs/value_map_pref_store.h`, `.cc`:
//!   [`value_map_pref_store`].
//! - `components/prefs/command_line_pref_store.h`, `.cc`:
//!   [`command_line_pref_store`].
//! - `components/supervised_user/core/browser/custodian.h`, `.cc`: [`custodian`].
//! - `components/supervised_user/core/browser/proto_fetcher_status.h`, `.cc`:
//!   [`proto_fetcher_status`].
//!
//! ## Not ported
//!
//! None of the C++ files of this slice is left out.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` of these test files is ported, in the module of its
//! file: `components/dbus/utils/read_write_value_unittest.cc`,
//! `components/dbus/xdg/request_unittest.cc`,
//! `components/on_device_translation/input_budget_unittest.cc`,
//! `components/webrtc_logging/common/partial_circular_buffer_unittest.cc` and
//! `components/supervised_user/core/browser/proto_fetcher_status_unittest.cc`.
//!
//! The tests of the D-Bus value round trip use [`fake_libdbus`], a copy of the
//! in-memory libdbus of `components-dbus-s1`. That one is private to its crate.
//!
//! ## Differences from the C++
//!
//! - The C++ templates `ReadValue` and `WriteValue` are selected by type. Here
//!   the types implement [`read_value::ReadFromMessage`] and
//!   [`write_value::WriteToMessage`], for the types that
//!   `components-dbus-s1` gives a D-Bus signature. A C++ struct is a Rust
//!   tuple of up to eight members, and `std::map` is a `BTreeMap`. A key that
//!   is already present keeps its first value, as `emplace` does.
//! - `Request` is generic over the traits [`xdg_request::PortalBus`] and
//!   [`xdg_request::PortalProxy`]. The real `dbus_s2::bus::Bus` and
//!   `dbus_s2::object_proxy::ObjectProxy` implement them. The variadic
//!   arguments of the C++ constructors are a closure that writes them.
//! - The C++ static constructors `HttpStatusOrNetError` and
//!   `GoogleServiceAuthError` have the names of the accessors, which Rust does
//!   not allow. They are `from_http_status_or_net_error` and
//!   `from_google_service_auth_error`. The constructors `Request` and
//!   `PartialCircularBuffer` are `new` and `create_*` or `with_wrap`.
//! - Callbacks of the request and of the input budget run without any
//!   `RefCell` borrow held. The C++ weak pointers are `Weak` references, and a
//!   request that has ended does nothing when its callbacks run.
//! - The portal request path is built as `base::nix::XdgDesktopPortalRequestPath`
//!   builds it, from the unique name and a token from `UnguessableToken`.
//! - A `ScopedFD` is `components_dbus_s1::types::ScopedFd`, which holds the
//!   number and does not close it. The test for the descriptor compares the
//!   numbers, because safe Rust cannot read from a raw descriptor.
//! - `PartialCircularBuffer` reads and writes the three `u32` header fields in
//!   native byte order, as the C++ struct has them. The C++ `DCHECK`s on the
//!   header are not checked. Arithmetic saturates where the C++ arithmetic
//!   would wrap, and a write stops where it would loop. For a header that the
//!   C++ code accepts, the results are the same.
//! - `InputBudget` gets its [`chromium_base::task::TaskQueue`] at construction.
//!   The C++ posts to the current sequenced task runner. A C++ `IsCancelled`
//!   is [`input_budget::ReserveCallback::cancellable`].
//! - `CronetUploadDataStream` keeps the state of `net::UploadDataStream` in its
//!   own module, since the base class cannot complete a callback from the
//!   delegate. Its net log events are not written.
//! - `CommandLinePrefStore` holds a `ValueMapPrefStore` instead of deriving
//!   from it, and holds its `CommandLine` in an `Rc`.
//! - `ValueMapPrefStore::get_value` returns a copy of the value. The C++ method
//!   returns a pointer into the store, which Rust cannot return from a `RefCell`.
//!   `get_mutable_value` takes a visitor, which must not call the store.
//! - `DCHECK` is `debug_assert!`, and `CHECK` is `assert!`. `LOG` and `VLOG`
//!   are not ported.

#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod command_line_pref_store;
pub mod cronet_metrics_util;
pub mod cronet_upload_data_stream;
pub mod custodian;
pub mod input_budget;
pub mod partial_circular_buffer;
pub mod proto_fetcher_status;
pub mod read_value;
pub mod value_map_pref_store;
pub mod write_value;
pub mod xdg_request;

pub use read_value::read_value;
pub use write_value::write_value;

#[cfg(test)]
mod fake_libdbus;
#[cfg(test)]
mod input_budget_tests;
#[cfg(test)]
mod partial_circular_buffer_tests;
#[cfg(test)]
mod proto_fetcher_status_tests;
#[cfg(test)]
mod read_write_value_tests;
#[cfg(test)]
mod xdg_request_tests;
