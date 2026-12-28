// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/services` directory.
//!
//! C++ files covered:
//!
//! - `chrome/services/file_util/single_file_tar_reader.{h,cc}`: [`single_file_tar_reader`].
//! - `chrome/services/readaloud/overview_response_parser.{h,cc}`: [`overview_response_parser`].
//! - `chrome/services/sharing/nearby/decoder/advertisement_decoder.{h,cc}`: [`advertisement_decoder`].
//! - `chrome/services/sharing/nearby/decoder/nearby_decoder.{h,cc}`: [`nearby_decoder`].
//! - `chrome/services/sharing/nearby/platform/ble_peripheral.{h,cc}`: [`ble_peripheral`].
//! - `chrome/services/sharing/nearby/platform/ble_medium.{h,cc}`: [`ble_medium`].
//!
//! ## State
//!
//! This crate has not been accepted, because the Wi-Fi LAN medium is not
//! ported, with its 24 C++ tests.
//!
//! ## Not ported
//!
//! - `chrome/services/sharing/nearby/platform/wifi_lan_medium.{h,cc}`: not
//!   ported yet. It is the one open part of this crate. Its functions are
//!   `missing` in PORTED.tsv, with the reason that it is not ported yet. That
//!   class needs traits for the TCP socket factory, CrosNetworkConfig, the
//!   firewall hole factory and the mDNS manager, plus the blocking calls on a
//!   sequenced task runner that the C++ uses.
//! - `chrome/services/sharing/nearby/decoder/nearby_decoder_decode_*_fuzzer.cc`:
//!   fuzzer entry points, which are not part of the service.
//!
//! ## Tests not ported
//!
//! - `chrome/services/sharing/nearby/platform/wifi_lan_medium_unittest.cc`: not
//!   ported yet. It tests `wifi_lan_medium`, which is not ported yet.
//!
//! Every other TEST and TEST_P of the ported test files is ported, including
//! `AdvertisementDecoderDeviceTypeTest`, whose four parameters run in one test.
//! `ble_medium_unittest.cc` is ported in full: its five TESTs are in
//! `ble_medium::tests`, with the fake adapter of `test_support/fake_adapter.cc`
//! written as a test-only type. The module has further tests of the adapter's
//! disconnect handlers and of the failure results.
//!
//! ## Differences from the C++
//!
//! - `single_file_tar_reader_unittest.cc` reads `test.tar` and
//!   `empty_file.tar` from the test data, which is not in the source tree. The
//!   Rust tests build an archive with the same layout in memory, and check the
//!   same expected values. `ExtractTarFile` is `extract_tar_file`, and
//!   `EmptyFile` is `empty_file`.
//! - `overview_response_parser_unittest.cc`, `InputLargerThan64KiBIsParsed`,
//!   checks a `BigBuffer` in shared memory. This port has no shared memory
//!   buffers. The test uses a byte slice of the same size.
//! - The title of an overview response is copied as text. The Rust protobuf
//!   reader rejects a string field that is not UTF-8, as the C++ test expects
//!   for titles and utterances.
//! - `ParsedOverviewResult::title` is cut with a helper that follows
//!   `base::TruncateUTF8ToByteSize`. It does not replace invalid bytes, because
//!   the input is already valid UTF-8.
//! - Mojo: `NearbySharingDecoder` owns the receiver. The pipe's target is a
//!   stateless object, so there is no reference cycle. The decode methods
//!   call their callbacks before they return, as the C++ does.
//! - `GetFileMetadata` and `GetTextMetadata` convert the proto `int64` size to
//!   the mojom `uint64` with `as`, which wraps a negative value, as the C++
//!   implicit conversion does.
//! - `GetIntroductionFrame` always sets `required_package`, also when the proto
//!   field is empty, because the mojom field is nullable and the C++ always sets
//!   it.
//! - `ByteArray` is `Vec<u8>` in `ble_peripheral`. The service UUIDs are
//!   `device::BluetoothUUID` values, and the keys of the device info's service
//!   data map are mojom UUIDs. The lookup compares them in canonical form, as
//!   the C++ map of `BluetoothUUID` does.
//!
//! The Nearby `api::BlePeripheral` class is the trait `ApiBlePeripheral`.
//!
//! - `ble_medium`: the synchronous `bluetooth::mojom::Adapter` calls are the
//!   traits `AdapterSync`, `AdvertisementSync` and `DiscoverySessionSync`. The
//!   observer events arrive through `chromium_mojom`'s `AdapterObserver`.
//! - `ble_medium`: the Nearby `api::BleMedium`, `api::BleSocket` and
//!   `CancellationFlag` classes are not in the source tree. The methods of
//!   `BleMedium` have their names. `connect` never returns a socket. The
//!   type of the accepted-connection callback is a generic parameter that
//!   `start_accepting_connections` never calls.
//! - `ble_medium`: the peripheral callbacks get a copy of the `BlePeripheral`
//!   and not a reference into the map, because a callback may call back into
//!   the medium. The C++ test compares the `api::BlePeripheral*` of two calls,
//!   which this port cannot do. It compares the name and the bytes instead.
//! - `ble_medium`: when the adapter closes an advertisement pipe or a discovery
//!   session pipe, the disconnect handler runs at that moment, as the mojo
//!   disconnect handler does. Dropping the remote does not run it.
//! - `ble_medium`: `Drop` of the state calls `Unregister` on each advertisement,
//!   as the C++ destructor does.
//! - `ble_medium`: the histograms are recorded in a `Histograms` that the caller
//!   passes, instead of `base::UmaHistogram*`.

pub mod advertisement_decoder;
pub mod ble_medium;
pub mod ble_peripheral;
pub mod nearby_decoder;
pub mod overview_response_parser;
pub mod single_file_tar_reader;
