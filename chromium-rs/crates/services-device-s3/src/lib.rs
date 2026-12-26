// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `services/device/usb`, `services/webnn`
//! and `services/data_decoder/public/cpp`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `services/device/usb/usb_descriptors.h` and `usb_descriptors.cc`:
//!   [`usb_descriptors`].
//! - `services/device/usb/webusb_descriptors.h` and `webusb_descriptors.cc`:
//!   [`webusb_descriptors`].
//! - `services/device/usb/usb_device.h` and `usb_device.cc`: [`usb_device`].
//! - `services/webnn/ort/ort_data_type.h` and `ort_data_type.cc`:
//!   [`ort_data_type`].
//! - `services/webnn/webnn_constant_operand.h` and `webnn_constant_operand.cc`:
//!   [`webnn_constant_operand`]. The class itself is in `services-webnn-s2`.
//! - `services/data_decoder/public/cpp/data_decoder.h` and `data_decoder.cc`:
//!   [`data_decoder`].
//! - `services/data_decoder/data_decoder_service.h` and `data_decoder_service.cc`:
//!   [`data_decoder_service`]. This is the central class of `data_decoder`.
//!
//! ## Not ported
//!
//! - The ONNX Runtime enum values in `ort_data_type.h`: the ONNX Runtime header
//!   is not in the tree, so the values are typed from the ONNX specification,
//!   and they are not compared with the header.
//! - `LOG`, `DLOG` and `DCHECK` calls: chromium-base has no logging facility.
//!   Assertions that stop the process in C++ are a panic here, and they are
//!   documented on each function.
//! - The image decoder that `data_decoder_service` binds on Blink platforms. The
//!   C++ build of this file without Blink `LOG(FATAL)`s, so the port panics.
//! - Platform-specific code for other systems is not ported, since the
//!   functions in the crate need no other system.
//!
//! ## Tests not ported
//!
//! - `data_decoder_unittest.cc`, `DataDecoderXmlTest.ParseXmlIsolated`: the test
//!   parses XML with the libxml reader of the real service through
//!   `test::InProcessDataDecoder`. libxml is not in any crate, and
//!   `services-data-decoder-s1` takes it as the `XmlReader` trait. The test
//!   support file `test_support/in_process_data_decoder.cc` is not in a crate
//!   either. The request path of `ParseXmlIsolated` is covered by the tests of
//!   `data_decoder`, with a fake service.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(...)>`, and mojo bindings are the emulation
//!   in `chromium-mojom`. A reply callback runs when the implementation calls it,
//!   which is inside the task that delivers the call. Calls are posted to the
//!   task queue and are not run at once.
//! - `DataDecoder` takes the [`chromium_base::task::TaskQueue`] it runs on,
//!   since chromium-base has no accessor for the current sequence.
//! - The idle timer resets the connection when it fires. A disconnected
//!   connection is started again on the next use, which the C++ `GetService`
//!   does by returning a new interface pointer.
//! - An interface association descriptor with `bLength` zero stops the loop that
//!   reads them (see `usb_descriptors`). The rest of the extra data is not read.
//! - Strings from mojom are converted from UTF-16 lossily, so an unpaired
//!   surrogate becomes U+FFFD.
//! - Interface association descriptors with the same `first_interface` are
//!   ordered by a stable sort, which keeps them in the order they were found.
//! - Maps keyed by index are `BTreeMap`, and UTF-16 strings are `Vec<u16>`.
//! - `DataDecoderService` takes the libxml reader factory and the zlib backend as
//!   arguments, since neither is in a crate. Its receivers hold it weakly.
//! - Panics are documented on each function that can panic. Data from callers
//!   and devices never panics: lengths are clamped and out-of-range reads give
//!   zero.

pub mod data_decoder;
pub mod data_decoder_service;
pub mod ort_data_type;
pub mod usb_descriptors;
pub mod usb_device;
pub mod webnn_constant_operand;
pub mod webusb_descriptors;

#[cfg(test)]
mod test_handle;
