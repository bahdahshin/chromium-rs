// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interfaces for the third-party libraries that ports call.
//!
//! The libraries themselves are not ported. A port takes the trait it needs as a
//! parameter, and tests pass a small fake. Plain data types are complete.
//!
//! | Library | Here |
//! |---|---|
//! | ICU | [`icu`] |
//! | Skia | [`skia`] |
//! | BoringSSL | [`crypto`] |
//! | SQLite, through `sql/` | [`sql`] |
//! | zlib, Brotli, zstd | [`Decompressor`] |
//! | QUICHE | [`quiche`] |

pub mod crypto;
pub mod icu;
pub mod quiche;
pub mod skia;
pub mod sql;

/// One compression format.
pub trait Decompressor {
    /// Returns `None` if the data is not valid, or if the output would be longer
    /// than `max_size`.
    fn decompress(&self, data: &[u8], max_size: usize) -> Option<Vec<u8>>;
}
