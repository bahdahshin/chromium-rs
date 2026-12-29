// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `device/bluetooth/floss` that are listed in
//! `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging: the `LOG`, `VLOG` and `DVLOG` lines of the C++ files. This crate
//!   has no logging, so those lines are left out, and the code around them is
//!   ported. A function that only logs, such as `HandleExported` and
//!   `OnUnregisterCallbacks`, is here with an empty body.
//!
//! ## Tests not ported
//!
//! None. The 17 tests of `floss_adapter_client_unittest.cc` are in
//! `floss_adapter_client/tests.rs`, with the same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - [`floss_adapter_client::FlossAdapterClient`] takes its bus as an
//!   [`floss_adapter_client::AdapterBus`]. The C++ class takes a `dbus::Bus`,
//!   which the `dbus_s2` bus cannot give for exported methods.
//! - The C++ `FlossProperty` is `floss_adapter_client::AdapterProperty`, over
//!   the same bus trait.
//! - The enums of the C++ class that are read from the wire, such as
//!   `BtPropertyType` and `BondState`, are wrappers around the raw value, as in
//!   `device_bluetooth_s3`, because C++ does not check the value either.
//! - `callback_path_index_` is an atomic counter, because it is global.
//! - Tests use the in-memory libdbus of `test_support`, and a fake bus that
//!   answers each method by its name, instead of gmock mocks. A call that has
//!   no handler gets no reply, as a gmock call without an action does.
//! - `FlossAdapterClient::create` returns an `Rc`, so observers and callbacks
//!   can hold weak references to the client.

pub mod floss_adapter_client;

#[cfg(test)]
mod test_support;
