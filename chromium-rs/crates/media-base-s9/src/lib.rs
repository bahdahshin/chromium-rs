// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/base`.
//!
//! ## Files ported
//!
//! - `media/base/media_client.h` and `media_client.cc`, in [`media_client`].
//! - `media/base/key_system_info.h` and `key_system_info.cc`, in
//!   [`key_system_info`].
//!
//! ## Not ported
//!
//! - `media/base/media_export.h`: the `MEDIA_EXPORT` macro only sets symbol
//!   visibility, and has no meaning in Rust.
//!
//! ## Tests not ported
//!
//! - None: the C++ directories have no unit tests for these files. The tests
//!   here are new.
//!
//! ## Differences from the C++
//!
//! - Types from other media files (`AudioType`, `VideoType`, `AudioCodec`,
//!   `EmeInitDataType`, `SupportedCodecs` and so on) are associated types of
//!   the traits.
//! - `SupportedCodecs` must have `EME_CODEC_NONE` as its `Default`: the default
//!   hardware-secure codecs come from it.
//! - `SetMediaClient` and `GetMediaClient` use [`media_client::MediaClientSlot`],
//!   which the embedder owns, instead of a process global.
//! - `GetMediaClient` is available in every build, not only for media's own
//!   code.
//! - `KeySystemInfos` and the callback are generic over the implementation.

pub mod key_system_info;
pub mod media_client;
