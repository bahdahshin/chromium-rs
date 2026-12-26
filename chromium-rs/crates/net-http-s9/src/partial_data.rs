// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/partial_data.{h,cc}`.
//!
//! `PartialData` handles range requests and their partial-content responses.
//! Those are stored in sparse cache entries. The class keeps track of the
//! range that the next cache or network request must fetch. `HttpCache` does
//! the reads and writes, and calls into this class at each step.
//!
//! The C++ weak pointer that `GetAvailableRange` gives back to the class is an
//! `Rc`/`Weak` pair. The fields that the callback changes (the start and length
//! of the cached part, and the callback the caller gave) are in a shared cell,
//! so the callback can run after the caller has moved the `PartialData` around.
//! If the `PartialData` is dropped first, the callback does nothing, and the
//! caller's callback is dropped with the cell, as with a `WeakPtr`.

use std::cell::RefCell;
use std::rc::Rc;

use http_util::{parse_range_header, HttpByteRange};
use net_base_s2::net_errors::{ERR_INVALID_ARGUMENT, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_http_s1::http_request_headers::{HttpRequestHeaders, RANGE};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s4::disk_cache::{Entry, RangeResult, RangeResultCallback};

/// The header that the stored and returned responses use for the length.
const LENGTH_HEADER: &[u8] = b"Content-Length";
/// The header that the stored and returned responses use for the range.
const RANGE_HEADER: &[u8] = b"Content-Range";
/// The data stream of an entry that holds the body of a non-sparse response.
const DATA_STREAM: i32 = 1;
/// `HTTP_PARTIAL_CONTENT` (206), as the raw status code.
const HTTP_PARTIAL_CONTENT: i32 = 206;
/// `HTTP_NOT_MODIFIED` (304), as the raw status code.
const HTTP_NOT_MODIFIED: i32 = 304;

/// The state that a `GetAvailableRange` completion changes. It is shared with
/// the callback given to the disk cache, which holds it weakly.
struct CachedRange {
    /// The beginning of the range. It may be the range being read, or the next
    /// range that will be read once the current network read succeeds.
    start: i64,
    /// The data not yet read, possibly overestimated. It may also hold a
    /// negative error code.
    min_len: i32,
    /// The callback from `should_validate_cache` that is waiting for the result.
    callback: Option<CompletionOnceCallback>,
}

/// Runs the `GetAvailableRange` completion: the C++ `GetAvailableRangeCompleted`.
fn get_available_range_completed(shared: &RefCell<CachedRange>, result: RangeResult) {
    debug_assert_ne!(result.net_error, ERR_IO_PENDING);
    let len_or_error = if result.net_error == OK {
        result.available_len
    } else {
        result.net_error
    };
    let callback = {
        let mut cached = shared.borrow_mut();
        cached.start = result.start;
        cached.min_len = len_or_error;
        cached.callback.take()
    };
    // `ShouldValidateCache` has an unusual convention where 0 denotes end of
    // file, so success is converted to 1. Errors are kept. The callback runs
    // after the borrow ends, since it may call back into this object.
    debug_assert!(callback.is_some(), "the callback must be waiting");
    if let Some(callback) = callback {
        callback(if len_or_error >= 0 { 1 } else { len_or_error });
    }
}

/// The header value of a byte range, as the C++ `GetHeaderValue` prints it.
///
/// C++ asserts that the range is valid, and in a release build it prints
/// whatever the fields hold. This prints the same text, including for invalid
/// ranges.
fn range_header_value(range: &HttpByteRange) -> Vec<u8> {
    let text = if range.is_suffix_byte_range() {
        format!("bytes=-{}", range.suffix_length())
    } else if !range.has_last_byte_position() {
        format!("bytes={}-", range.first_byte_position())
    } else {
        format!(
            "bytes={}-{}",
            range.first_byte_position(),
            range.last_byte_position()
        )
    };
    text.into_bytes()
}

/// Range request state for an HTTP cache transaction.
pub struct PartialData {
    // The portion we are trying to get, either from the cache or the network.
    current_range_start: i64,
    /// Inclusive.
    current_range_end: i64,
    cached: Rc<RefCell<CachedRange>>,
    /// The size of the whole resource.
    resource_size: i64,
    /// The range requested by the user.
    user_byte_range: HttpByteRange,
    /// The range requested by the user, interpreted in the context of the
    /// stored length.
    byte_range: HttpByteRange,
    /// The clean set of extra headers (no ranges).
    extra_headers: HttpRequestHeaders,
    range_requested: bool,
    /// True if the next range entry is already stored.
    range_present: bool,
    final_range: bool,
    sparse_entry: bool,
    /// We have an incomplete 200 stored.
    truncated: bool,
    /// Only used for truncated entries.
    initial_validation: bool,
}

impl Default for PartialData {
    /// The C++ default constructor.
    fn default() -> Self {
        Self::new()
    }
}

impl PartialData {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self {
            current_range_start: 0,
            current_range_end: 0,
            cached: Rc::new(RefCell::new(CachedRange {
                start: 0,
                min_len: 0,
                callback: None,
            })),
            resource_size: 0,
            user_byte_range: HttpByteRange::new(),
            byte_range: HttpByteRange::new(),
            extra_headers: HttpRequestHeaders::new(),
            range_requested: false,
            range_present: false,
            final_range: false,
            sparse_entry: true,
            truncated: false,
            initial_validation: false,
        }
    }

    /// Examines the request `headers` and checks that the requested range can be
    /// processed. Returns true if it can, and false otherwise.
    pub fn init(&mut self, headers: &HttpRequestHeaders) -> bool {
        let Some(range_header) = headers.get_header_view(RANGE) else {
            self.range_requested = false;
            return false;
        };
        self.range_requested = true;

        let Some(ranges) = parse_range_header(range_header) else {
            return false;
        };
        let [range] = ranges.as_slice() else {
            return false;
        };

        // We can handle this range request.
        self.byte_range = *range;
        self.user_byte_range = *range;
        if !self.byte_range.is_valid() {
            return false;
        }
        self.current_range_start = self.byte_range.first_byte_position();
        true
    }

    /// Sets the headers that byte range requests are made with. These are the
    /// request's extra headers, with the byte range headers removed.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the headers were already set (the C++ `DCHECK`).
    pub fn set_headers(&mut self, headers: &HttpRequestHeaders) {
        debug_assert!(self.extra_headers.is_empty());
        self.extra_headers = headers.clone();
    }

    /// Restores the byte range header, by adding the range to the headers given
    /// to `set_headers`.
    pub fn restore_headers(&self, headers: &mut HttpRequestHeaders) {
        debug_assert!(self.current_range_start >= 0 || self.byte_range.is_suffix_byte_range());
        let end = if self.byte_range.is_suffix_byte_range() {
            self.byte_range.suffix_length()
        } else {
            self.byte_range.last_byte_position()
        };

        *headers = self.extra_headers.clone();
        if self.truncated || !self.byte_range.is_valid() {
            return;
        }

        let range = if self.current_range_start < 0 {
            HttpByteRange::suffix(end)
        } else {
            HttpByteRange::bounded(self.current_range_start, end)
        };
        headers.set_header(RANGE, &range_header_value(&range));
    }

    /// Starts the checks for a cache validation. Returns 0 when the request has
    /// reached its end, so no bytes should be returned to the user. Returns a
    /// positive number when `prepare_cache_validation` should be called next, or
    /// an error code. If it returns `ERR_IO_PENDING`, `callback` is run with the
    /// result when it is ready.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the current range starts before 0.
    pub fn should_validate_cache(
        &mut self,
        entry: &mut dyn Entry,
        callback: CompletionOnceCallback,
    ) -> i32 {
        debug_assert!(self.current_range_start >= 0);

        // Scan the disk cache for the first cached portion within this range.
        let mut len = self.get_next_range_len();
        if len == 0 {
            return 0;
        }

        if self.sparse_entry {
            let weak = Rc::downgrade(&self.cached);
            let completion: RangeResultCallback = Box::new(move |result| {
                if let Some(shared) = weak.upgrade() {
                    get_available_range_completed(&shared, result);
                }
            });
            let range = entry.get_available_range(self.current_range_start, len, completion);
            let min_len = if range.net_error == OK {
                range.available_len
            } else {
                range.net_error
            };
            let mut cached = self.cached.borrow_mut();
            cached.min_len = min_len;
            if min_len == ERR_IO_PENDING {
                debug_assert!(cached.callback.is_none());
                cached.callback = Some(callback);
                return ERR_IO_PENDING;
            }
            cached.start = range.start;
        } else if !self.truncated {
            if self.byte_range.has_first_byte_position()
                && self.byte_range.first_byte_position() >= self.resource_size
            {
                // The caller should take care of this condition, because
                // `is_requested_range_ok` should have failed. It is checked here to
                // be consistent.
                len = 0;
            }
            let mut cached = self.cached.borrow_mut();
            cached.min_len = len;
            cached.start = self.current_range_start;
        }

        let min_len = self.cached_min_len();
        if min_len < 0 {
            return min_len;
        }
        // A positive number to indicate success, versus error or finished.
        1
    }

    /// Builds the headers for the cache validation of the next range to fetch.
    ///
    /// The C++ method also takes the entry, and does not use it. It is not
    /// taken here.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the current range starts before 0, or the cached
    /// length is negative.
    pub fn prepare_cache_validation(&mut self, headers: &mut HttpRequestHeaders) {
        debug_assert!(self.current_range_start >= 0);
        debug_assert!(self.cached_min_len() >= 0);

        let len = self.get_next_range_len();
        if len == 0 {
            // The stored body is empty, so use the original range header.
            headers.set_header(RANGE, &range_header_value(&self.user_byte_range));
            return;
        }

        self.range_present = false;
        *headers = self.extra_headers.clone();

        if self.cached_min_len() == 0 {
            // We don't have anything else stored.
            self.final_range = true;
            let start = if self.byte_range.has_last_byte_position() {
                self.current_range_start.wrapping_add(i64::from(len))
            } else {
                0
            };
            self.cached.borrow_mut().start = start;
        }

        if self.current_range_start == self.cached_start() {
            // The data lives in the cache.
            self.range_present = true;
            self.current_range_end = self
                .cached_start()
                .wrapping_add(i64::from(self.cached_min_len()))
                .wrapping_sub(1);
            if len == self.cached_min_len() {
                self.final_range = true;
            }
        } else {
            // This range is not in the cache.
            self.current_range_end = self.cached_start().wrapping_sub(1);
        }

        let range = HttpByteRange::bounded(self.current_range_start, self.current_range_end);
        headers.set_header(RANGE, &range_header_value(&range));
    }

    /// True if the current range is stored in the cache.
    pub fn is_current_range_cached(&self) -> bool {
        self.range_present
    }

    /// True if the current range is the last one needed to fulfill the user's
    /// request.
    pub fn is_last_range(&self) -> bool {
        self.final_range
    }

    /// Extracts info from the headers already stored in the cache. Returns false
    /// if there is any problem with the headers.
    ///
    /// `truncated` is true if we have an incomplete 200 entry, because a
    /// transfer was interrupted. `writing_in_progress` is true if a transfer for
    /// this entry's payload is still in progress.
    ///
    /// `deps` supplies the time parsing that `HasStrongValidators` needs.
    pub fn update_from_stored_headers(
        &mut self,
        deps: &dyn ResponseHeadersDeps,
        headers: &HttpResponseHeaders,
        entry: &dyn Entry,
        truncated: bool,
        writing_in_progress: bool,
    ) -> bool {
        // `Vary: range` is a problem when the pieces are glued together, so give up
        // on it.
        let mut iter = 0usize;
        while let Some(vary) = headers.enumerate_header(Some(&mut iter), b"vary") {
            if vary.eq_ignore_ascii_case(b"range") {
                return false;
            }
        }

        self.resource_size = 0;

        if truncated {
            debug_assert_eq!(headers.response_code(), 200);
            // We don't have the real length, and the user may be trying to create a
            // sparse entry, so do not write to this entry.
            if self.byte_range.is_valid() {
                return false;
            }
            if !headers.has_strong_validators(deps) {
                return false;
            }
            // Avoid resuming when there is no content length. That was not always
            // the case, so check again here.
            let total_length = match headers.get_content_length() {
                Some(length) if length > 0 => length,
                _ => return false,
            };
            let Ok(total_length) = i64::try_from(total_length) else {
                return false;
            };

            // For a truncated entry, first send a network request for a 1 byte
            // range with `If-Range:` to probe support for resumption. Setting the
            // current range start and the cached start below, with any positive
            // cached length, results in that request.
            //
            // `initial_validation` tells `HttpCache::Transaction` that this is
            // what is happening. If it sees a 206 with the flag set, it calls
            // `set_range_to_start_download`, and then restarts the process for the
            // whole file. A 200 response to the probe is returned to the user as is.
            self.truncated = true;
            self.initial_validation = true;
            self.sparse_entry = false;

            let current_len = entry.get_data_size(DATA_STREAM);
            self.byte_range.set_first_byte_position(current_len);
            self.resource_size = total_length;
            self.current_range_start = current_len;
            let len = i32::try_from(current_len).unwrap_or(i32::MAX);
            let mut cached = self.cached.borrow_mut();
            cached.min_len = len;
            cached.start = current_len.wrapping_add(1);
            return true;
        }

        self.sparse_entry = headers.response_code() == HTTP_PARTIAL_CONTENT;
        if writing_in_progress || self.sparse_entry {
            // `writing_in_progress` means another transaction is still fetching the
            // body. Then the only way to see the length is the Content-Length the
            // server sent, since `get_data_size` would return only what has been
            // written so far.
            //
            // `sparse_entry` means a 206. `fix_content_length` makes the stored
            // Content-Length the full length, while `get_data_size` is not usable,
            // because the data is stored with `write_sparse_data`.
            self.resource_size = headers
                .get_content_length()
                .and_then(|length| i64::try_from(length).ok())
                .unwrap_or(-1);
            if self.resource_size <= 0 {
                return false;
            }
        } else {
            // `get_data_size` is preferred when it can be used, since it also works
            // for content without a Content-Length, such as chunked content.
            self.resource_size = entry.get_data_size(DATA_STREAM);
        }

        if self.sparse_entry {
            // A stored 206 needs strong validators, because the cached data and the
            // network data may be stitched together.
            if !headers.has_strong_validators(deps) {
                return false;
            }
            // Make sure that this really is a sparse entry.
            return entry.could_be_sparse();
        }
        true
    }

    /// Sets the current range to start the download again at zero, for a
    /// truncated entry.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the entry is not truncated, or is sparse.
    pub fn set_range_to_start_download(&mut self) {
        debug_assert!(self.truncated);
        debug_assert!(!self.sparse_entry);
        self.current_range_start = 0;
        self.cached.borrow_mut().start = 0;
        self.initial_validation = false;
    }

    /// True if the requested range is valid for the stored data.
    pub fn is_requested_range_ok(&mut self) -> bool {
        if self.byte_range.is_valid() {
            if !self.byte_range.compute_bounds(self.resource_size) {
                return false;
            }
            if self.truncated {
                return true;
            }
            if self.current_range_start < 0 {
                self.current_range_start = self.byte_range.first_byte_position();
            }
        } else {
            // This is not a range request, but we have partial data stored.
            self.current_range_start = 0;
            self.byte_range
                .set_last_byte_position(self.resource_size.wrapping_sub(1));
        }
        let rv = self.current_range_start >= 0;
        if !rv {
            self.current_range_start = 0;
        }
        rv
    }

    /// True if the response headers are what we expect.
    pub fn response_headers_ok(&mut self, headers: &HttpResponseHeaders) -> bool {
        if headers.response_code() == HTTP_NOT_MODIFIED {
            if !self.byte_range.is_valid() || self.truncated {
                return true;
            }
            // We must have a complete range here.
            return self.byte_range.has_first_byte_position()
                && self.byte_range.has_last_byte_position();
        }

        let mut start = 0i64;
        let mut end = 0i64;
        let mut total_length = 0i64;
        if !headers.get_content_range_for_206(&mut start, &mut end, &mut total_length) {
            return false;
        }
        if total_length <= 0 {
            return false;
        }
        debug_assert_eq!(headers.response_code(), 206);

        // A server should return a valid content length with a 206, but the
        // requirement is relaxed, since some servers do not.
        let expected_length = end.wrapping_sub(start).wrapping_add(1) as u64;
        if let Some(content_length) = headers.get_content_length() {
            if content_length != expected_length {
                return false;
            }
        }

        if self.resource_size == 0 {
            // First response. Take our values from the ones the server provided.
            self.resource_size = total_length;
            if !self.byte_range.has_first_byte_position() {
                self.byte_range.set_first_byte_position(start);
                self.current_range_start = start;
            }
            if !self.byte_range.has_last_byte_position() {
                self.byte_range.set_last_byte_position(end);
            }
        } else if self.resource_size != total_length {
            return false;
        }

        if self.truncated && !self.byte_range.has_last_byte_position() {
            self.byte_range.set_last_byte_position(end);
        }

        if start != self.current_range_start {
            return false;
        }

        if self.current_range_end == 0 {
            // There is nothing in the cache.
            debug_assert!(self.byte_range.has_last_byte_position());
            self.current_range_end = self.byte_range.last_byte_position();
            if self.current_range_end >= self.resource_size {
                // The real file size was not known, and the server says the requested
                // range goes past the size. Fix it.
                self.current_range_end = end;
                self.byte_range.set_last_byte_position(end);
            }
        }

        // If a range is received, but it is not exactly the one asked for, signal
        // an error, to avoid trouble.
        end == self.current_range_end
    }

    /// Fixes the response headers to include the right content length and range.
    /// `success` is the result of the whole request. If it is false, the status
    /// becomes 416.
    ///
    /// Several requests may be made to complete the user's range. So this assumes
    /// that everything is fine, and says that what was requested is returned.
    pub fn fix_response_headers(&self, headers: &mut HttpResponseHeaders, success: bool) {
        if self.truncated {
            return;
        }

        if !success {
            headers.replace_status_line(b"HTTP/1.1 416 Requested Range Not Satisfiable");
            headers.set_header(
                RANGE_HEADER,
                format!("bytes 0-0/{}", self.resource_size).as_bytes(),
            );
            headers.set_header(LENGTH_HEADER, b"0");
            return;
        }

        if self.byte_range.is_valid() && self.resource_size != 0 {
            headers.update_with_new_range(&self.byte_range, self.resource_size, !self.sparse_entry);
        } else {
            if headers.response_code() == HTTP_PARTIAL_CONTENT {
                // The C++ code asks whether changing the protocol version is safe. It
                // changes it, as C++ does.
                headers.replace_status_line(b"HTTP/1.1 200 OK");
            }
            headers.remove_header(RANGE_HEADER);
            headers.set_header(LENGTH_HEADER, self.resource_size.to_string().as_bytes());
        }
    }

    /// Fixes the content length that is stored in the cache.
    pub fn fix_content_length(&self, headers: &mut HttpResponseHeaders) {
        headers.set_header(LENGTH_HEADER, self.resource_size.to_string().as_bytes());
    }

    /// Reads up to `data_len` bytes from the cache into `data`, for the current
    /// range. The completion of an asynchronous read is passed to `callback`, and
    /// the caller then calls `on_cache_read_completed`.
    pub fn cache_read(
        &mut self,
        entry: &mut dyn Entry,
        data: Rc<dyn IOBuffer>,
        data_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let read_len = data_len.min(self.cached_min_len());
        if read_len == 0 {
            return 0;
        }

        if self.sparse_entry {
            entry.read_sparse_data(self.current_range_start, data, read_len, callback)
        } else {
            if self.current_range_start > i64::from(i32::MAX) {
                return ERR_INVALID_ARGUMENT;
            }
            entry.read_data(
                DATA_STREAM,
                self.current_range_start,
                data,
                read_len,
                callback,
            )
        }
    }

    /// True if the length returned by the network is reasonable. It is checked
    /// before the transition to writing the cache.
    pub fn is_network_read_ok(&self, data_len: i32) -> bool {
        // Check that the network has not gone past the range.
        if data_len != 0 {
            let write_end_inclusive = self
                .current_range_start
                .checked_add(i64::from(data_len) - 1);
            match write_end_inclusive {
                Some(end) if end <= self.current_range_end => {}
                _ => return false,
            }
        }
        true
    }

    /// Writes `data_len` bytes to the cache, for the current range.
    pub fn cache_write(
        &mut self,
        entry: &mut dyn Entry,
        data: Rc<dyn IOBuffer>,
        data_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        if self.sparse_entry {
            return entry.write_sparse_data(self.current_range_start, data, data_len, callback);
        }
        if self.current_range_start > i64::from(i32::MAX) {
            return ERR_INVALID_ARGUMENT;
        }
        entry.write_data(
            DATA_STREAM,
            self.current_range_start,
            data,
            data_len,
            callback,
            true,
        )
    }

    /// Updates the state about the current range. Call it when `cache_read`
    /// finishes.
    pub fn on_cache_read_completed(&mut self, result: i32) {
        if result > 0 {
            self.current_range_start = self.current_range_start.wrapping_add(i64::from(result));
            let mut cached = self.cached.borrow_mut();
            cached.min_len = cached.min_len.wrapping_sub(result);
            debug_assert!(cached.min_len >= 0);
        }
    }

    /// Updates the state about the current range. Call it after data is received
    /// from the network.
    pub fn on_network_read_completed(&mut self, result: i32) {
        if result > 0 {
            self.current_range_start = self.current_range_start.wrapping_add(i64::from(result));
        }
    }

    /// True if this is the initial validation of a truncated entry.
    pub fn initial_validation(&self) -> bool {
        self.initial_validation
    }

    /// True if the request has a Range header.
    pub fn range_requested(&self) -> bool {
        self.range_requested
    }

    /// The start of the cached part of the range.
    fn cached_start(&self) -> i64 {
        self.cached.borrow().start
    }

    /// The length of the cached part of the range, or a negative error code.
    fn cached_min_len(&self) -> i32 {
        self.cached.borrow().min_len
    }

    /// The length to use when scanning the cache. Returns 0 if the resource size
    /// is not known. A range with no last byte is scanned up to `i32::MAX`.
    fn get_next_range_len(&self) -> i32 {
        if self.resource_size == 0 {
            return 0;
        }
        let mut range_len = if self.byte_range.has_last_byte_position() {
            self.byte_range
                .last_byte_position()
                .wrapping_sub(self.current_range_start)
                .wrapping_add(1)
        } else {
            i64::from(i32::MAX)
        };
        if range_len > i64::from(i32::MAX) {
            range_len = i64::from(i32::MAX);
        }
        // The C++ `static_cast<int32_t>`. The value is in range, except that it may
        // be negative when the range is inverted, as in C++.
        range_len as i32
    }
}
