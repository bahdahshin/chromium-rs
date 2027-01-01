// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/loader/url_loader_wrapper.h`: the interface of the loader that
//! fetches the PDF over HTTP. There is no `.cc` for this header in the slice,
//! so the port is the trait [`URLLoaderWrapper`], which the caller implements.
//!
//! The callbacks of the C++ `base::OnceCallback` are `Box<dyn FnOnce>`.

/// `chrome_pdf::URLLoaderWrapper`: one HTTP connection of the PDF loader.
pub trait URLLoaderWrapper {
    /// `GetContentLength()`: the length of the content, or -1 when it is
    /// unknown or malformed.
    fn get_content_length(&self) -> i64;

    /// `IsAcceptRangesBytes()`: whether the response headers contain
    /// `accept-ranges`.
    fn is_accept_ranges_bytes(&self) -> bool;

    /// `IsContentEncoded()`: whether the content is encoded in the response.
    fn is_content_encoded(&self) -> bool;

    /// `GetContentType()`: the content type of the response. The header value
    /// is kept as bytes.
    fn get_content_type(&self) -> Vec<u8>;

    /// `GetContentDisposition()`: the content disposition of the response. The
    /// header value is kept as bytes.
    fn get_content_disposition(&self) -> Vec<u8>;

    /// `GetStatusCode()`: the status code of the response.
    fn get_status_code(&self) -> i32;

    /// `IsMultipart()`: whether the response contains several parts.
    fn is_multipart(&self) -> bool;

    /// `GetByteRangeStart(uint64_t* start)`: when the response holds a byte
    /// range, the start of the range. When it holds the full document, `None`.
    fn get_byte_range_start(&self) -> Option<u64>;

    /// `Close()`: closes the connection.
    fn close(&mut self);

    /// `OpenRange(url, referrer_url, position, size, callback)`: opens a new
    /// connection and sends a byte range request. `callback` receives whether
    /// the request succeeded.
    fn open_range(
        &mut self,
        url: &str,
        referrer_url: &str,
        position: u32,
        size: u32,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `ReadResponseBody(buffer, callback)`: reads the body of the response
    /// into `buffer`. The buffer must be large enough for the bytes to read.
    /// The read may be partial. `callback` receives the number of bytes read.
    fn read_response_body(&mut self, buffer: &mut [u8], callback: Box<dyn FnOnce(i32)>);
}
