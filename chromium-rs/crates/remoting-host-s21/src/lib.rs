// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/host` and `pdf` directories
//! that are listed in `PORTED.tsv`: the register-support-host request classes,
//! the FTL listeners of the host, the PDF ink undo/redo model and the SIMD blend
//! functions of the PDF paint manager.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `remoting/host/register_support_host_request.h`: only its interface is used.
//!   It is in `remoting-host-s20`.
//! - The Highway SIMD code of `pdf/paint_manager_simd.cc` and its runtime
//!   dispatch. The blend functions are ported as per-pixel loops with the same
//!   arithmetic.
//! - The `static_assert` on `ENABLE_PDF_INK2` in the PDF ink undo/redo model: it
//!   is a build flag check.
//! - `LOG` and `HOST_LOG` messages.
//! - `remoting/proto/internal_stubs.cc`: its stub values are written in
//!   `corp_register_support_host_request.rs`.
//!
//! ## Tests not ported
//!
//! None. The tests that use the fixed RSA key of
//! `remoting/base/test_rsa_key_pair.h` are ported with a generated key, since
//! the key library of this crate (`test_support::FakeKeyLibrary`) cannot parse
//! the fixed key. They check the host against the public key of the generated
//! pair.
//!
//! ## Differences from the C++
//!
//! - `RegisterSupportHostRequestBase` takes the build version, the ChromeOS flag
//!   and the Linux distribution as a [`register_support_host_request_base::HostEnvironment`],
//!   since `version.h` is generated and is not in the tree.
//! - The C++ callbacks that hold `this` unretained hold a `Weak` here.
//! - The `ProtobufHttpClient` takes its task queue in the constructor.
//! - The blend functions are not vectorized.
//! - The PDF paint manager test uses a fixed-seed generator instead of
//!   `RandBytes`.
//! - The echo listener keeps at most 16 bytes of the payload, moved back to a
//!   character boundary when the cut would split a character. The generated
//!   message holds text, so a cut inside a character cannot be kept as bytes.

pub mod corp_register_support_host_request;
pub mod ftl_echo_message_listener;
pub mod ftl_host_change_notification_listener;
pub mod ftl_listener_host;
pub mod paint_manager_simd;
pub mod pdf_ink_undo_redo_model;
pub mod register_support_host_request_base;
pub mod remoting_register_support_host_request;
#[cfg(test)]
mod test_support;
