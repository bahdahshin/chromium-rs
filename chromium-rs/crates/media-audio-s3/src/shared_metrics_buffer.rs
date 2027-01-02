// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/metrics/shared_metrics_buffer.h`.
//!
//! The C++ class lives in shared memory, and its value is read and written
//! under a one-writer seqlock (`device::OneWriterSeqLock`). No crate has that
//! lock, so [`OneWriterSeqLock`] is the trait with the four calls that the
//! class makes. The lock, and the atomic access to the value that it protects,
//! must be provided by the implementation.
//!
//! The C++ `std::atomic_ref` loads and stores of `data` are ordinary copies
//! here. Their ordering comes from the seqlock.

/// The calls of `device::OneWriterSeqLock` that `SharedMetricsBuffer` makes.
pub trait OneWriterSeqLock {
    /// `ReadBegin(max_read_attempts)`: returns the version to check with
    /// [`OneWriterSeqLock::read_retry`].
    fn read_begin(&self, max_read_attempts: u32) -> i32;
    /// `ReadRetry(version)`: true if the value was written while it was read.
    fn read_retry(&self, version: i32) -> bool;
    /// `WriteBegin()`.
    fn write_begin(&mut self);
    /// `WriteEnd()`.
    fn write_end(&mut self);
}

/// `SharedMetricsBuffer<T>`. `L` is the seqlock.
pub struct SharedMetricsBuffer<T: Copy, L: OneWriterSeqLock> {
    pub data: T,
    pub seq_lock: L,
}

impl<T: Copy, L: OneWriterSeqLock> SharedMetricsBuffer<T, L> {
    /// Reads the value into `out`. Returns false if the value was written
    /// more than four times during the reads, which is the C++ `kMaxRetries`.
    pub fn read(&self, out: &mut T) -> bool {
        const K_MAX_RETRIES: u32 = 5;
        const K_MAX_READ_ATTEMPTS: u32 = 32;
        let mut retries: u32 = 0;
        loop {
            let version = self.seq_lock.read_begin(K_MAX_READ_ATTEMPTS);
            *out = self.data;
            if !(self.seq_lock.read_retry(version) && {
                retries += 1;
                retries < K_MAX_RETRIES
            }) {
                break;
            }
        }
        // Fewer than `K_MAX_RETRIES` retries count as success.
        retries < K_MAX_RETRIES
    }

    /// Writes `in` under the seqlock.
    pub fn write(&mut self, input: T) {
        self.seq_lock.write_begin();
        self.data = input;
        self.seq_lock.write_end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A seqlock whose reads always see a change, for the retry limit, or
    /// never do. The calls are counted.
    #[derive(Default)]
    struct FakeSeqLock {
        retry_reads: bool,
        read_begins: Cell<u32>,
        writes: u32,
    }

    impl OneWriterSeqLock for FakeSeqLock {
        fn read_begin(&self, max_read_attempts: u32) -> i32 {
            assert_eq!(32, max_read_attempts);
            self.read_begins.set(self.read_begins.get() + 1);
            0
        }
        fn read_retry(&self, _version: i32) -> bool {
            self.retry_reads
        }
        fn write_begin(&mut self) {
            self.writes += 1;
        }
        fn write_end(&mut self) {}
    }

    #[test]
    fn write_then_read_returns_the_value() {
        let mut buffer = SharedMetricsBuffer {
            data: 0u64,
            seq_lock: FakeSeqLock::default(),
        };
        buffer.write(42);
        assert_eq!(1, buffer.seq_lock.writes);
        let mut out = 0u64;
        assert!(buffer.read(&mut out));
        assert_eq!(42, out);
        assert_eq!(1, buffer.seq_lock.read_begins.get());
    }

    #[test]
    fn read_gives_up_after_five_retries() {
        let buffer = SharedMetricsBuffer {
            data: 7u32,
            seq_lock: FakeSeqLock {
                retry_reads: true,
                ..FakeSeqLock::default()
            },
        };
        let mut out = 0u32;
        assert!(!buffer.read(&mut out));
        // The value of the last attempt is still copied.
        assert_eq!(7, out);
        // One read, then four retries: the fifth retry is not made.
        assert_eq!(5, buffer.seq_lock.read_begins.get());
    }
}
