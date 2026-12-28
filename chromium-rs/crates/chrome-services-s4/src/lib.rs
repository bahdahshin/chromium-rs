// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `chrome/services/file_util/zip_file_creator.{h,cc}`
//! - `chrome/services/media_gallery_util/ipc_data_source.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/ble_v2_gatt_client.{h,cc}`
//! - `chrome/updater/pkg_tag.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The LOG and VLOG calls. `redact` and `file_error_name` format the text for
//!   them, but nothing is logged.
//! - `ble_v2_gatt_client.cc`, `CancelPendingTasks`: the C++ signals the
//!   `WaitableEvent`s of calls that are still waiting. The port has no waiting
//!   calls, so there is nothing to signal.
//! - The thread checks (`DCHECK_CALLED_ON_VALID_THREAD`, `RunsTasksInCurrentSequence`)
//!   and the `DCHECK(zip_file.IsValid())` in `ZipFileCreator::CreateZipFile`.
//!   The Mojo file handle in chromium-mojom has no validity test.
//! - The nearby `api::ble_v2::GattClient` interface and its `WriteType` enum are
//!   in third_party/nearby, which is not in the crates. Write and subscription
//!   are `NOTIMPLEMENTED` in the C++ too, and return false here.
//! - The `ZipFileCreator` constructor and the Mojo pipe wiring are ported on
//!   `chromium-mojom` bindings. `bluetooth::mojom::Device` is in chromium-mojom,
//!   but its replies come by callback, which cannot be waited for here. The
//!   client therefore calls the `SyncDevice` trait. `MediaDataSource` is not in
//!   chromium-mojom, so it is a trait too.
//!
//! ## Tests not ported
//!
//! All 11 `TEST_F` of `ble_v2_gatt_client_unittest.cc` are ported. None are
//! left out. `DisconnectHandler` checks a different thing: a `GattService` is a
//! plain struct with no destructor hook, so the port checks that the device is
//! dropped and the services are forgotten.
//!
//! The C++ has no unit tests for `zip_file_creator`, `ipc_data_source` and
//! `pkg_tag`. The tests of those files are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Blocking Mojo calls. The BLE client posts each `bluetooth::mojom::Device`
//!   call to a sequenced task runner and waits on a `WaitableEvent`. The port calls
//!   the `SyncDevice` trait directly and gets the reply at once. The caller must
//!   supply a synchronous device. The zip creator uses `SyncDirectory` in the same
//!   way for the blocking `filesystem::mojom::Directory` calls.
//! - Shared buffer. `IpcDataSource::read` takes an `Rc<RefCell<Vec<u8>>>`, not a
//!   `base::span`, because a reply can arrive after the call returns. The
//!   `media::DataSource` trait takes a `&mut [u8]` and so is not implemented.
//! - `ipc_data_source`: a reply that is larger than the destination is refused.
//!   The port reports `READ_ERROR` and copies nothing. The C++ `copy_prefix_from`
//!   requires the reply to fit.
//! - `ble_v2_gatt_client`: a read whose failure carries a value, or a success
//!   without one, returns `None` in the port. The C++ CHECKs both cases. A call
//!   after the device is gone returns `false` or `None`.
//! - `ble_v2_gatt_client`: `read_characteristic` returns the bytes of the value
//!   as `Vec<u8>`, as the C++ `std::string` holds them. A value that is not UTF-8
//!   is returned unchanged.
//! - `pkg_tag`: `create_pkg_binary` takes the XML decoder and the zlib
//!   uncompress as traits. `Document::get_root` cannot be null in Rust, so the
//!   C++ null-root check is not needed.
//! - `pkg_tag`: the table of contents size check adds `header.size` and the
//!   compressed size with checked arithmetic. The C++ `size_t` sum wraps, and the
//!   port reports `BufferTooSmall` instead.
//! - `pkg_tag`: `BinaryInterface::set_tag` takes `&mut self`, as the C++ `SetTag`
//!   is not `const`. The trait is declared in this file because the
//!   `certificate_tag` module of `chrome-updater-s2` is not compiled in its crate.
//! - `zip_file_creator`: `Info::last_modified` is the Mojo seconds value (`f64`).
//!   `chromium_base::time::Time` has no constructor from a float of seconds.
//! - `zip_file_creator`: paths are `String`, with the rules of `base::FilePath`
//!   on Linux (`/` is the separator).

pub mod ble_v2_gatt_client;
pub mod ipc_data_source;
pub mod pkg_tag;
pub mod zip_file_creator;

/// A task runner that runs posted tasks later, in order: a stand-in for
/// `base::TaskRunner` and `base::SequencedTaskRunner`. The task closures are
/// not `Send`, so they run on the thread that owns the runner.
pub trait TaskRunner {
    /// Posts `task` to run later.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}
