// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `chrome/services/printing/public/mojom`,
//! `chrome/services/sharing` and `chrome/services/speech/soda` that are in this
//! slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/services/printing/public/mojom/pdf_render_settings_mojom_traits.h`
//!   and `.cc`: [`pdf_render_settings_mojom_traits`].
//! - `chrome/services/printing/public/mojom/pdf_to_pwg_raster_converter_mojom_traits.h`
//!   and `.cc`: [`pdf_to_pwg_raster_converter_mojom_traits`].
//! - `chrome/services/sharing/public/cpp/advertisement.h` and `.cc`:
//!   [`advertisement`].
//! - `chrome/services/sharing/webrtc/p2p_async_address_resolver.h` and `.cc`:
//!   [`p2p_async_address_resolver`].
//! - `chrome/services/sharing/webrtc/ipc_packet_socket_factory.h` and `.cc`:
//!   [`ipc_packet_socket_factory`].
//! - `chrome/services/speech/soda/soda_async_impl.h`: [`soda_async_impl`]. The
//!   header has no `.cc`.
//!
//! ## Not ported
//!
//! - The Windows-only modes of `PdfRenderSettings::Mode` and the Windows-only
//!   fields of the printing mojom types. The Linux and ChromeOS sides are
//!   ported.
//! - The webrtc types are not in any crate. [`ipc_packet_socket_factory`] takes
//!   them as the traits `WebrtcSocketTypes`, `AsyncPacketSocket`,
//!   `PacketSocketFactory` and `AsyncDnsResolverInterface`. The caller supplies
//!   the `PacketSocketFactory::OPT_*` flag values through `WebrtcSocketTypes`.
//! - The `webrtc::Environment` argument of the factory methods, which none of
//!   them uses.
//! - The `SODA` library itself. [`soda_async_impl::SodaAsyncLibrary`] is what
//!   the header declares, and the library implements it outside this crate.
//!
//! ## Tests not ported
//!
//! - All `TEST`s of `chrome/services/sharing/public/cpp/advertisement_unittest.cc`
//!   are ported in [`advertisement`].
//! - `chrome/services/speech/soda/soda_async_impl.h` has no unit test.
//!
//! ## Differences from the C++
//!
//! - The mojom traits are two functions per struct, `to_mojom` and `read`, in
//!   place of the generated serializer's calls to the trait templates. `read`
//!   returns `None` where the C++ returns `false`.
//! - [`ipc_packet_socket_factory`] takes the random source and the task queue
//!   in its factory constructor, since the client needs them and the C++ gets
//!   them from globals. The sockets are `Rc`-based and single-threaded.
//! - Callbacks are boxed closures, and the `void*` handles of the SODA header
//!   are not needed.
//! - The NOTREACHED and CHECK checks of the C++ are `panic!`, `unreachable!` or
//!   `assert!`, and the DCHECK checks are `debug_assert!`.
//! - The listener of [`ipc_packet_socket_factory::AsyncPacketSocketListener`]
//!   replaces the signal connections of the webrtc base class.

pub mod advertisement;
pub mod ipc_packet_socket_factory;
pub mod p2p_async_address_resolver;
pub mod pdf_render_settings_mojom_traits;
pub mod pdf_to_pwg_raster_converter_mojom_traits;
pub mod soda_async_impl;
