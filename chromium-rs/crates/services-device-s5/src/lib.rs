// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `services/device/hid` files, `services/device/public/cpp/hid`,
//! `services/device/media_transfer_protocol` and
//! `services/preferences/public/cpp/tracked/tracked_preference_histogram_names`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/device/hid/hid_report_descriptor_item.h`,
//!   `services/device/hid/hid_report_descriptor_item.cc`:
//!   [`hid_report_descriptor_item`].
//! - `services/device/hid/hid_item_state_table.h`,
//!   `services/device/hid/hid_item_state_table.cc`: [`hid_item_state_table`].
//! - `services/device/hid/hid_report_item.h`,
//!   `services/device/hid/hid_report_item.cc`: [`hid_report_item`].
//! - `services/device/hid/hid_collection.h`,
//!   `services/device/hid/hid_collection.cc`: [`hid_collection`].
//! - `services/device/public/cpp/hid/hid_report_utils.h`,
//!   `services/device/public/cpp/hid/hid_report_utils.cc`: [`hid_report_utils`].
//! - `services/device/media_transfer_protocol/media_transfer_protocol_daemon_client.h`,
//!   `services/device/media_transfer_protocol/media_transfer_protocol_daemon_client.cc`:
//!   [`media_transfer_protocol_daemon_client`].
//! - `services/preferences/public/cpp/tracked/tracked_preference_histogram_names.h`,
//!   `services/preferences/public/cpp/tracked/tracked_preference_histogram_names.cc`:
//!   [`tracked_preference_histogram_names`].
//!
//! Not in any slice, but ported because the tests of this crate need them:
//!
//! - `services/device/hid/hid_report_descriptor.h`,
//!   `services/device/hid/hid_report_descriptor.cc`: [`hid_report_descriptor`],
//!   the parser that the tests drive.
//! - `services/device/public/cpp/test/test_report_descriptors.h`,
//!   `services/device/public/cpp/test/test_report_descriptors.cc`: the report
//!   descriptor data, in the `test_report_descriptors` module, which is only
//!   compiled for tests.
//!
//! ## Not ported
//!
//! - The `.proto` files that `media_transfer_protocol_daemon_client.cc` decodes
//!   are not in the tree, so the decoding is behind the [`media_transfer_protocol_daemon_client::MtpProtoDecoder`]
//!   trait. The caller supplies the implementation.
//! - The `cros_system_api` constants for the mtpd service names, interfaces and
//!   methods are not in the tree, so the caller supplies them as [`media_transfer_protocol_daemon_client::MtpdNames`].
//! - Logging is not written. See "Differences from the C++".
//!
//! ## Tests not ported
//!
//! - `services/device/hid/hid_report_descriptor_unittest.cc` is ported in full,
//!   all 48 tests, in `hid_report_descriptor_tests`.
//! - The other unit tests that mention HID classes
//!   (`hid_preparsed_data_unittest.cc`, `hid_manager_unittest.cc`,
//!   `hid_device_info_unittest.cc`, `hid_connection_unittest.cc`,
//!   `hid_connection_impl_unittest.cc`, `hid_blocklist_unittest.cc`) test
//!   `HidPreparsedData`, `HidConnection`, `HidManager`, `HidDeviceInfo`,
//!   `HidBlocklist`, which are in other slices.
//! - The C++ tree has no unit test for `media_transfer_protocol_daemon_client`,
//!   so there is none to port.
//!
//! ## Differences from the C++
//!
//! - `LOG(WARNING)` and `LOG(ERROR)` calls are not written. The rest of the
//!   behaviour is kept, including the limit on the number of warnings in
//!   `HidCollection::get_max_report_sizes`, which only affects logging.
//! - `HidCollection` is shared with `Rc`. Its parent pointer is a `Weak`, and
//!   its children and report maps are in `RefCell`s. `get_parent`,
//!   `get_children` and the report accessors return `Rc` or `Ref` values, not
//!   raw pointers and references.
//! - Report maps are `BTreeMap`s ordered by report ID, so the order of the
//!   reports in the mojom output is deterministic. The C++ `unordered_map`
//!   order is not specified.
//! - `HidReportDescriptorItem::create` returns `None` for an empty byte slice.
//!   The C++ code needs at least one byte to read the item header.
//! - `HidItemStateTable::set_item_value` panics where the C++ code hits
//!   `NOTREACHED()`. The collection parser never passes such a tag.
//! - Constants of the mojom are read from the generated `mojom::hid` module of
//!   `chromium-mojom`.
//! - `ReportInfo` is a struct of booleans with the bit positions of a
//!   little-endian machine. Its two reserved bytes are not kept.
//! - `MediaTransferProtocolDaemonClient` is a trait with an implementation,
//!   `MediaTransferProtocolDaemonClientImpl`, created by [`media_transfer_protocol_daemon_client::create`].
//!   The D-Bus proxy is supplied by the caller through `dbus-s2`.
//! - The mtpd names are passed in as [`media_transfer_protocol_daemon_client::MtpdNames`], not compiled in from
//!   `cros_system_api`.
//! - An unknown `file_type` in a `GetFileInfo` reply makes the whole reply fail
//!   and calls the error callback. The C++ code converts the value with a
//!   `static_cast`, so an unknown value reaches the callers.
//! - The `OnSignalConnected` log line is not written.
//! - `CloseStorage`, `CreateDirectory`, `RenameObject` and `DeleteObject` share
//!   one reply handler, `on_empty_reply`, since they only check that the reply
//!   is empty.

// The C++ names of constants and associated constants are kept.
#![allow(non_upper_case_globals)]

pub mod hid_collection;
pub mod hid_item_state_table;
pub mod hid_report_descriptor;
pub mod hid_report_descriptor_item;
pub mod hid_report_item;
pub mod hid_report_utils;
pub mod media_transfer_protocol_daemon_client;
pub mod tracked_preference_histogram_names;

#[cfg(test)]
mod hid_report_descriptor_tests;
#[cfg(test)]
pub mod test_report_descriptors;
