// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/base/synchronization/one_writer_seqlock.cc`.

use std::sync::atomic::{fence, AtomicI32, Ordering};

/// A SeqLock that handles only one writer and multiple readers.
///
/// Readers call `read_begin`, copy the data, and call `read_retry`. The
/// writer calls `write_begin`, updates the data, and calls `write_end`.
#[derive(Debug)]
pub struct OneWriterSeqLock {
    sequence: AtomicI32,
}

impl Default for OneWriterSeqLock {
    fn default() -> Self {
        Self::new()
    }
}

impl OneWriterSeqLock {
    pub fn new() -> Self {
        Self {
            sequence: AtomicI32::new(0),
        }
    }

    /// Returns the sequence number when it is even, or when it has retried
    /// `max_retries` times. Calling `read_begin` (which uses `u32::MAX`
    /// retries) does not return until the sequence number is even.
    pub fn read_begin(&self) -> i32 {
        self.read_begin_max_retries(u32::MAX)
    }

    /// Like `read_begin`, but gives up after `max_retries` retries.
    pub fn read_begin_max_retries(&self, max_retries: u32) -> i32 {
        let mut version = 0;
        for i in 0..=max_retries {
            version = self.sequence.load(Ordering::Acquire);

            // If the counter is even, then the associated data might be in a
            // consistent state, so we can try to read.
            if version & 1 == 0 {
                break;
            }

            // Otherwise, the writer is in the middle of an update. Retry the
            // read. Thread yield is avoided during the first 10 iterations.
            if i > 10 {
                std::thread::yield_now();
            }
        }
        version
    }

    /// Returns true if the sequence number was updated since `version` was
    /// read, so that the read must be attempted again.
    pub fn read_retry(&self, version: i32) -> bool {
        // Load fence, read membarrier.
        fence(Ordering::Acquire);
        self.sequence.load(Ordering::Relaxed) != version
    }

    pub fn write_begin(&self) {
        // Increment the sequence number to odd to indicate the beginning of a
        // write update.
        let version = self.sequence.fetch_add(1, Ordering::Relaxed);
        fence(Ordering::Release);
        debug_assert!((version & 1) == 0);
        // Store fence, write membarrier.
    }

    pub fn write_end(&self) {
        // Increment the sequence to an even number to indicate the completion
        // of a write update.
        // Store fence, write membarrier.
        let version = self.sequence.fetch_add(1, Ordering::Release);
        debug_assert!((version & 1) != 0);
    }
}

#[cfg(test)]
mod tests {
    use super::OneWriterSeqLock;
    use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

    const NUM_READER_THREADS: usize = 10;

    #[test]
    fn many_threads() {
        let seqlock = OneWriterSeqLock::new();
        let data: [AtomicU32; 32] = std::array::from_fn(|_| AtomicU32::new(0));
        let ready = AtomicI32::new(0);

        std::thread::scope(|scope| {
            for _ in 0..NUM_READER_THREADS {
                scope.spawn(|| {
                    while ready.load(Ordering::Relaxed) == 0 {
                        std::thread::yield_now();
                    }

                    for _ in 0..1000 {
                        let mut copy = [0u32; 32];
                        loop {
                            let version = seqlock.read_begin();
                            for (c, d) in copy.iter_mut().zip(&data) {
                                *c = d.load(Ordering::Relaxed);
                            }
                            if !seqlock.read_retry(version) {
                                break;
                            }
                        }
                        for j in 1..32 {
                            assert_eq!(copy[j], copy[0].wrapping_add(copy[j - 1]));
                        }
                    }

                    ready.fetch_sub(1, Ordering::Relaxed);
                });
            }

            // The main thread is the writer, and the spawned are readers.
            let mut counter: u32 = 0;
            loop {
                let mut new_data = [0u32; 32];
                new_data[0] = counter;
                counter = counter.wrapping_add(1);
                for i in 1..32 {
                    new_data[i] = new_data[0].wrapping_add(new_data[i - 1]);
                }
                seqlock.write_begin();
                for (d, v) in data.iter().zip(new_data) {
                    d.store(v, Ordering::Relaxed);
                }
                seqlock.write_end();

                if counter == 1 {
                    ready.fetch_add(NUM_READER_THREADS as i32, Ordering::Relaxed);
                }

                if ready.load(Ordering::Relaxed) == 0 {
                    break;
                }
            }
        });
    }

    #[test]
    fn max_retries() {
        let seqlock = OneWriterSeqLock::new();
        let ready = AtomicI32::new(0);
        const NUM_READER_THREADS: i32 = 3;

        std::thread::scope(|scope| {
            for _ in 0..NUM_READER_THREADS {
                scope.spawn(|| {
                    while ready.load(Ordering::Relaxed) == 0 {
                        std::thread::yield_now();
                    }
                    for _ in 0..10 {
                        let version = seqlock.read_begin_max_retries(100);
                        assert_ne!(version & 1, 0);
                    }
                    ready.fetch_sub(1, Ordering::Relaxed);
                });
            }

            // The main thread is the writer, and the spawned are readers.
            seqlock.write_begin();
            ready.fetch_add(NUM_READER_THREADS, Ordering::Relaxed);
            while ready.load(Ordering::Relaxed) != 0 {
                std::thread::yield_now();
            }
            seqlock.write_end();
        });
    }
}
