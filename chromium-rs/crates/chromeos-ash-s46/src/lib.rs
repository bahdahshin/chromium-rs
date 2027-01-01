// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the chromeos-ash slice s46: the C++ files listed in `PORTED.tsv`.
//!
//! Each module follows one C++ file (or a pair of `.h`/`.cc` files):
//!
//! - [`anr_mojom`]: local types for the ARC ANR mojom enums, which the
//!   generated crate does not have.
//! - [`appid_util`]: the Chromebox for Meetings app id check.
//! - [`arc_metrics_anr`]: the ARC ANR metrics recorder, with its timers.
//! - [`caption_bubble_settings_impl`]: the settings of the Boca caption bubble,
//!   in the profile's preferences.
//! - [`ble_synchronizer`]: the queue of Bluetooth advertisement and discovery
//!   commands, with the pause of 200 ms between two commands.
//! - [`chrome_browser_delegates`]: the delegate interfaces of the auth factor
//!   config service.
//! - [`cicp`]: the CICP to Skia YUV colour space conversion.
//! - [`data_document_loader`]: the document loader over a PDF buffer.
//! - [`dates`]: the PDF date parser.
//! - [`dbus_thread_manager_base`]: the D-Bus thread manager base.
//! - [`device_sync_type_converters`]: the network request error conversion.
//! - [`gpu_peak_memory_mojom_traits`]: the GPU peak memory enum conversions.
//! - [`nearby_metrics_recorder`]: the Nearby connection metrics recorder trait.
//! - [`path_util`]: the user-visible folder paths.
//! - [`pdfium_mem_buffer_file_write`]: the PDFium file writer into memory.
//! - [`phone_hub_metrics_recorder`]: the Phone Hub connection metrics recorder.
//! - [`privileged_host_device_setter_base`]: the base of the privileged host
//!   device setters.
//! - [`proto_http_stream_parser`]: the protobuf HTTP stream parser.
//! - [`shared_image_metadata_mojom_traits`]: the shared image metadata traits.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the files of this crate. The C struct `FPDF_FILEWRITE` and the
//! Skia headers are not in the source tree, so their calls are taken as
//! parameters or traits, as described below.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of the files of this crate.
//!
//! ## Differences from the C++
//!
//! - `pdfium_mem_buffer_file_write`: `WriteBlockImpl` is
//!   [`pdfium_mem_buffer_file_write::PDFiumMemBufferFileWrite::write_block_impl`],
//!   which takes the writer and the block as a slice. The C struct pointer and
//!   size are converted by the FFI layer that receives the callback.
//! - `cicp::cicp_get_sk_color_space`: the values of `SkNamedTransferFn::CicpId`
//!   are parameters (`SkNamedTransferFnIds`), and `SkColorSpace::MakeCICP` is the
//!   trait [`cicp::SkColorSpaceMakeCicp`].
//! - Timers are emulated with `TaskQueue` delayed tasks that are cancelled on
//!   drop, and repeating timers re-post themselves.
//! - Functions that `CHECK` in C++ return `Option`, or `panic!` where no result is
//!   possible (for example [`data_document_loader`]).
//! - Extensible mojom enums are modelled as newtypes over `i32`.
//! - `path_util`: the default download directory is computed on each call, not
//!   cached.
//! - `dbus_thread_manager_base` takes the build flag and the switch value as
//!   parameters, and the D-Bus thread and bus come from a `DBusConnector`.
//! - `dates`: leap seconds are rejected.
//! - `caption_bubble_settings_impl`: the tests of the C++ file are ported. The
//!   language tag is the text of the tag, and `base::i18n::GetLanguageTagFromString`
//!   is the trait [`caption_bubble_settings_impl::LanguageTagParser`]. The
//!   `CaptionBubbleSettings` trait is `components-search-provider-logos-s1`, and
//!   the preferences are `components-prefs-s2`.
//! - `ble_synchronizer`: the queue keeps its state in a shared cell, since the
//!   Bluetooth callbacks and the posted completion reach it. The four methods of
//!   the C++ `BleSynchronizerBase` are inherent methods here, and the trait of
//!   `chromeos-ash-s41` is not implemented, because its `command_queue` returns a
//!   reference into the object. The Bluetooth adapter, advertisement and session
//!   are traits of the module, with the calls of this class. The timer is a
//!   [`chromium_base::task::TaskQueue`] delayed task. The clock is passed in,
//!   since chromium-base has no system clock. The `PA_LOG` warning of a stop
//!   command whose discovery session is gone is not written, since this crate
//!   has no logging.
//! - `caption_bubble_settings_impl`: the constructor takes the language tag
//!   parser (ICU, `base::i18n::GetLanguageTagFromString`) and the feature list
//!   as parameters. A language tag is its text, without canonical form.
//! - `proto_http_stream_parser` reads the protobuf wire format itself, since the
//!   protobuf source is not in the tree.

pub mod anr_mojom;
pub mod appid_util;
pub mod arc_metrics_anr;
pub mod ble_synchronizer;
pub mod caption_bubble_settings_impl;
pub mod chrome_browser_delegates;
pub mod cicp;
pub mod data_document_loader;
pub mod dates;
pub mod dbus_thread_manager_base;
pub mod device_sync_type_converters;
pub mod gpu_peak_memory_mojom_traits;
pub mod nearby_metrics_recorder;
pub mod path_util;
pub mod pdfium_mem_buffer_file_write;
pub mod phone_hub_metrics_recorder;
pub mod privileged_host_device_setter_base;
pub mod proto_http_stream_parser;
pub mod shared_image_metadata_mojom_traits;

#[cfg(test)]
mod ble_synchronizer_tests;
#[cfg(test)]
mod caption_bubble_settings_impl_tests;
