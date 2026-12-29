// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_writer_in_memory.{h,cc}`.
//!
//! The C++ writer is reference counted, and its callback runs when the last
//! reference goes away. Here the writer is owned, so dropping it is that event.
//!
//! The UMA histogram is recorded into a [`Histograms`] given to the writer. Its
//! bucket limits (1 to 100000000, 50 buckets) are not kept, because the stand-in
//! records samples only.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use net_base_s2::hash_value::SHA256HashValue;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use services_network_s3::shared_dictionary_constants::get_dictionary_size_limit;
use services_network_s4::shared_dictionary_writer::SharedDictionaryWriter;

/// `SharedDictionaryWriterInMemory::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterResult {
    /// `kSuccess`: the whole dictionary was stored.
    Success,
    /// `kErrorAborted`: the writer was dropped before the end.
    ErrorAborted,
    /// `kErrorSizeZero`: nothing was written.
    ErrorSizeZero,
    /// `kErrorSizeExceedsLimit`: the dictionary is larger than the limit.
    ErrorSizeExceedsLimit,
}

/// `SharedDictionaryWriterInMemory::FinishCallback`. It gets the result, the
/// buffer (`None` on an error), its size, and the SHA-256 hash of the dictionary.
pub type FinishCallback =
    Box<dyn FnOnce(WriterResult, Option<Rc<dyn IOBuffer>>, usize, SHA256HashValue)>;

/// The name of the histogram of the dictionary size.
const DICTIONARY_SIZE_HISTOGRAM: &str = "Net.SharedDictionaryWriterInMemory.DictionarySize";

/// `network::SharedDictionaryWriterInMemory`: stores a dictionary in memory.
pub struct SharedDictionaryWriterInMemory {
    /// Taken when the callback runs, so that it runs at most once.
    finish_callback: Option<FinishCallback>,
    hash: Hasher,
    data: Vec<Vec<u8>>,
    total_size: usize,
    histograms: Histograms,
}

impl SharedDictionaryWriterInMemory {
    /// `SharedDictionaryWriterInMemory(finish_callback)`. The hash starts with
    /// `primitives`, which the C++ gets from `crypto::hash`.
    pub fn new(
        primitives: &dyn Primitives,
        histograms: Histograms,
        finish_callback: FinishCallback,
    ) -> Self {
        Self {
            finish_callback: Some(finish_callback),
            hash: Hasher::new(primitives, HashKind::Sha256),
            data: Vec::new(),
            total_size: 0,
            histograms,
        }
    }

    /// Runs the callback once, with `result` and no buffer.
    fn run_error(&mut self, result: WriterResult) {
        if let Some(finish_callback) = self.finish_callback.take() {
            finish_callback(result, None, 0, SHA256HashValue::default());
        }
    }
}

impl Drop for SharedDictionaryWriterInMemory {
    /// The destructor reports the abort, if the dictionary was not finished.
    fn drop(&mut self) {
        self.run_error(WriterResult::ErrorAborted);
    }
}

impl SharedDictionaryWriter for SharedDictionaryWriterInMemory {
    /// `Append(data)`: stores the bytes. A write that makes the dictionary larger
    /// than the size limit ends the writer with `ErrorSizeExceedsLimit`.
    fn Append(&mut self, data: &[u8]) {
        if self.finish_callback.is_none() {
            return;
        }
        // An overflow is more than the limit, so it is reported as the limit error.
        let checked_total_size = self.total_size.saturating_add(data.len());
        if checked_total_size > get_dictionary_size_limit() {
            self.data.clear();
            self.run_error(WriterResult::ErrorSizeExceedsLimit);
            return;
        }
        self.total_size = checked_total_size;
        self.hash.update(data);
        self.data.push(data.to_vec());
    }

    /// `Finish()`: stores the dictionary, or reports that it is empty.
    fn Finish(&mut self) {
        let Some(finish_callback) = self.finish_callback.take() else {
            return;
        };
        let mut sha256 = SHA256HashValue::default();
        self.hash.finish(&mut sha256);
        if self.total_size == 0 {
            finish_callback(
                WriterResult::ErrorSizeZero,
                None,
                0,
                SHA256HashValue::default(),
            );
            return;
        }
        let mut buffer = IOBufferWithSize::new(self.total_size);
        {
            let span = buffer.span_mut();
            let mut position = 0;
            for item in &self.data {
                let end = position + item.len();
                if let Some(target) = span.get_mut(position..end) {
                    target.copy_from_slice(item);
                }
                position = end;
            }
        }
        self.data.clear();
        self.histograms
            .record(DICTIONARY_SIZE_HISTOGRAM, self.total_size as i64);
        let buffer: Rc<dyn IOBuffer> = Rc::new(buffer);
        finish_callback(WriterResult::Success, Some(buffer), self.total_size, sha256);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::hash::sha256;
    use crypto_s1::reference::ReferencePrimitives;
    use services_network_s3::shared_dictionary_constants::set_dictionary_size_limit_for_testing;
    use std::cell::RefCell;

    const TEST_DATA: &[u8] = b"Hello world";
    const TEST_DATA1: &[u8] = b"Hello ";
    const TEST_DATA2: &[u8] = b"world";

    /// The record of the callback: the result, the bytes, the size and the hash.
    type Record = Rc<RefCell<Option<(WriterResult, Option<Vec<u8>>, usize, SHA256HashValue)>>>;

    fn recording_callback(record: &Record) -> FinishCallback {
        let record = record.clone();
        Box::new(move |result, buffer, size, hash| {
            let bytes = buffer.map(|buffer| buffer.first(size).to_vec());
            *record.borrow_mut() = Some((result, bytes, size, hash));
        })
    }

    #[test]
    fn simple_write() {
        let primitives = ReferencePrimitives;
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        writer.Append(TEST_DATA);
        writer.Finish();
        let outcome = record.borrow_mut().take();
        let Some((result, bytes, size, hash)) = outcome else {
            panic!("the finish callback did not run");
        };
        assert_eq!(result, WriterResult::Success);
        assert_eq!(bytes.as_deref(), Some(TEST_DATA));
        assert_eq!(size, TEST_DATA.len());
        assert_eq!(hash, sha256(&primitives, TEST_DATA));
    }

    #[test]
    fn multiple_write() {
        let primitives = ReferencePrimitives;
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        writer.Append(TEST_DATA1);
        writer.Append(TEST_DATA2);
        writer.Finish();
        let joined = [TEST_DATA1, TEST_DATA2].concat();
        let outcome = record.borrow_mut().take();
        let Some((result, bytes, _size, hash)) = outcome else {
            panic!("the finish callback did not run");
        };
        assert_eq!(result, WriterResult::Success);
        assert_eq!(bytes.as_deref(), Some(joined.as_slice()));
        assert_eq!(hash, sha256(&primitives, &joined));
    }

    #[test]
    fn aborted_without_write() {
        let primitives = ReferencePrimitives;
        let record = Rc::new(RefCell::new(None));
        let writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        drop(writer);
        let outcome = record.borrow_mut().take();
        assert_eq!(
            outcome.map(|(result, ..)| result),
            Some(WriterResult::ErrorAborted)
        );
    }

    #[test]
    fn aborted_after_write() {
        let primitives = ReferencePrimitives;
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        writer.Append(TEST_DATA);
        drop(writer);
        let outcome = record.borrow_mut().take();
        assert_eq!(
            outcome.map(|(result, ..)| result),
            Some(WriterResult::ErrorAborted)
        );
    }

    #[test]
    fn error_size_zero() {
        let primitives = ReferencePrimitives;
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        writer.Finish();
        drop(writer);
        let outcome = record.borrow_mut().take();
        assert_eq!(
            outcome.map(|(result, ..)| result),
            Some(WriterResult::ErrorSizeZero)
        );
    }

    #[test]
    fn error_size_exceeds_limit() {
        let primitives = ReferencePrimitives;
        let _limit = set_dictionary_size_limit_for_testing(TEST_DATA1.len());
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            Histograms::default(),
            recording_callback(&record),
        );
        writer.Append(TEST_DATA1);
        assert!(record.borrow().is_none());
        writer.Append(b"x");
        let outcome = record.borrow_mut().take();
        assert_eq!(
            outcome.map(|(result, ..)| result),
            Some(WriterResult::ErrorSizeExceedsLimit)
        );
        // Appending and finishing after the error must not run the callback again.
        writer.Append(TEST_DATA2);
        writer.Finish();
        assert!(record.borrow().is_none());
    }

    #[test]
    fn success_records_the_size_histogram() {
        let primitives = ReferencePrimitives;
        let histograms = Histograms::default();
        let record = Rc::new(RefCell::new(None));
        let mut writer = SharedDictionaryWriterInMemory::new(
            &primitives,
            histograms.clone(),
            recording_callback(&record),
        );
        writer.Append(TEST_DATA);
        writer.Finish();
        assert_eq!(
            histograms.samples(DICTIONARY_SIZE_HISTOGRAM),
            vec![TEST_DATA.len() as i64]
        );
    }
}
