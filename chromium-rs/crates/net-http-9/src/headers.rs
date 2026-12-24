// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Header access traits.
//!
//! The C++ code reads headers from `HttpRequestHeaders` and
//! `HttpResponseHeaders`. Those classes are not part of this crate, so the
//! caller supplies them through these traits.

use http_util::{is_non_coalescing_header, ValuesIterator};

/// The part of `HttpRequestHeaders` that the cache code reads.
pub trait RequestHeaders {
    /// `HttpRequestHeaders::GetHeader`: the value of the header `name`, if any.
    /// `name` is matched case-insensitively by the implementation.
    fn get_header(&self, name: &str) -> Option<&[u8]>;
}

/// The part of `HttpResponseHeaders` that the cache and cookie code reads.
pub trait ResponseHeaders {
    /// The raw value of each header line named `name`, in the order they were
    /// received. `name` is matched case-insensitively by the implementation.
    fn header_values(&self, name: &str) -> Vec<&[u8]>;

    /// `HttpResponseHeaders::EnumerateHeader(nullptr, name)`.
    ///
    /// The C++ parser splits each header line on commas, unless the header is
    /// non-coalescing, and keeps only the pieces. So this returns the first
    /// comma-separated piece of the first line, with LWS trimmed. A quoted
    /// comma does not split.
    fn enumerate_header(&self, name: &str) -> Option<&[u8]> {
        let value = self.header_values(name).into_iter().next()?;
        if value.is_empty() || is_non_coalescing_header(name.as_bytes()) {
            return Some(value);
        }
        ValuesIterator::new(value, b',', false).next()
    }

    /// `HttpResponseHeaders::GetNormalizedHeader`: the comma-separated pieces of
    /// every line, joined with ", ". `None` if the header is absent.
    fn get_normalized_header(&self, name: &str) -> Option<Vec<u8>> {
        let values = self.header_values(name);
        if values.is_empty() {
            return None;
        }
        let coalescable = !is_non_coalescing_header(name.as_bytes());
        let mut joined = Vec::new();
        let mut first = true;
        for value in values {
            let pieces: Vec<&[u8]> = if coalescable && !value.is_empty() {
                ValuesIterator::new(value, b',', false).collect()
            } else {
                vec![value]
            };
            for piece in pieces {
                if !first {
                    joined.extend_from_slice(b", ");
                }
                joined.extend_from_slice(piece);
                first = false;
            }
        }
        Some(joined)
    }
}
