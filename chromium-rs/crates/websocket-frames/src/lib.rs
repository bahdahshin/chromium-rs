// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! WebSocket frame and extension parsing, ported from Chromium's
//! `net/websockets`.
//!
//! Ported files:
//!
//! - `net/websockets/websocket_frame.{h,cc}`: module [`frame`]
//! - `net/websockets/websocket_frame_parser.{h,cc}`: module [`frame_parser`]
//! - `net/websockets/websocket_extension.{h,cc}`: module [`extension`]
//! - `net/websockets/websocket_extension_parser.{h,cc}`: module
//!   [`extension_parser`]
//! - `net/websockets/websocket_deflate_parameters.{h,cc}`: module
//!   [`deflate_parameters`]
//!
//! Unit tests were ported from the matching `*_test.cc` files, with the
//! same inputs and expected values. Not ported: `websocket_frame_perftest.cc`,
//! the fuzzers, and the parity fuzz test, which compared two implementations
//! that no longer both exist here.
//!
//! # Differences from the C++
//!
//! Types and ownership:
//!
//! - `base::span`, `std::string` and `std::string_view` become slices, `String`
//!   and `&str`. `unique_ptr` becomes owned values.
//! - Parsed frame payloads are `&mut [u8]` views of the caller's buffer, which
//!   keeps the C++ lifetime rules in the type system.
//! - `WebSocketFrameParser::decode` appends to a caller-supplied `Vec`, as the
//!   C++ does. The `Vec` keeps chunks produced before an error, matching C++.
//! - `WebSocketFrameHeader::opcode` is a `u8` (C++ `int`). Values above 15 are
//!   accepted and masked to four bits when writing. The C++ DCHECKs are not
//!   reproduced.
//! - `WebSocketError` is replaced by [`frame_parser::FrameParseError`] and by
//!   the `close_code` constants. `WebSocketErrorToNetError` and
//!   `net::Error` are not ported.
//! - `ParseCloseFrame` returns the reason as `&str`. Invalid UTF-8 gives the
//!   same result as the C++.
//!
//! Behaviour that differs:
//!
//! - `write_frame_header` returns `WriteHeaderError::MaskingKeyMismatch` when
//!   the masking key does not match `header.masked`. The C++ only checks this
//!   with DCHECKs, and a missing key crashes it.
//! - `write_frame_header` does not reject a `payload_length` above
//!   `i64::MAX`. The C++ has only a DCHECK for this. The length is written
//!   as given, which is the same as the C++ release build, and the result is
//!   not a valid RFC 6455 length.
//! - `WebSocketDeflateParameters::from_extension` returns the parameters or an
//!   error. The C++ `Initialize` leaves a partly filled object behind on
//!   failure. This port does not.
//! - `WebSocketDeflateParameters` setters return `Result` where the C++ had
//!   DCHECKs on window bits.
//! - `WebSocketExtension::Parameter::with_value` returns `None` for an empty or
//!   non-token value, where the C++ DCHECKs.
//! - `ParseWebSocketExtensions` returns an empty `Vec` on error, as the C++
//!   does. A `Result` would be more idiomatic, but the same behaviour is kept.
//! - `is_valid_as_request` always returns true. The C++ checks are DCHECKs on
//!   invariants that the type already guarantees.
//!
//! Not ported:
//!
//! - `GenerateWebSocketMaskingKey` needs a cryptographic random source, and
//!   this crate has no dependencies. Callers must supply their own key.
//! - The vectorised masking path. `mask_payload` is a plain byte loop. It
//!   gives the same result for any offset and length, and the alignment test
//!   checks that.
//! - The `ContextTakeOverMode` enum comes from `WebSocketDeflater` in C++.
//!   `websocket_deflater` is not ported, so the enum is defined in
//!   [`deflate_parameters`].
//! - The Rust-or-C++ switch in `ParseWebSocketExtensions`, its feature flag,
//!   and its FFI header. The existing `websocket_extension_parser.rs` used the
//!   FFI. This crate has no FFI and no unsafe code.

pub mod deflate_parameters;
pub mod extension;
pub mod extension_parser;
pub mod frame;
pub mod frame_parser;
