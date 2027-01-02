// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/debugger/rwlock.h` and `.cc`.
//!
//! A spinning reader-writer lock with the C++ names. `state` is the number of
//! readers, or -1 while a writer holds the lock. The methods do not return a
//! guard, as in C++, so each `read_lock` must be paired with `read_unlock`.

use std::hint;
use std::sync::atomic::{AtomicI32, Ordering};

/// `rwlock::RWLock`.
#[derive(Debug, Default)]
pub struct RWLock {
    state: AtomicI32,
}

impl RWLock {
    /// `RWLock()`: no readers and no writer.
    pub fn new() -> Self {
        Self {
            state: AtomicI32::new(0),
        }
    }

    /// `ReadLock()`: waits until no writer holds the lock, then counts one reader.
    pub fn read_lock(&self) {
        let mut expected = self.state.load(Ordering::Acquire);
        let mut desired = expected.wrapping_add(1);
        if expected == -1 {
            expected = 0;
            desired = 1;
        }
        while let Err(current) =
            self.state
                .compare_exchange_weak(expected, desired, Ordering::SeqCst, Ordering::Acquire)
        {
            expected = current;
            if expected == -1 {
                // A thread is writing. Wait for write-release to read.
                expected = 0;
            }
            desired = expected.wrapping_add(1);
        }
    }

    /// `ReadUnlock()`: removes one reader.
    pub fn read_unlock(&self) {
        self.state.fetch_sub(1, Ordering::SeqCst);
    }

    /// `WriteLock()`: waits until there are no readers and no writer, then takes
    /// the lock.
    pub fn write_lock(&self) {
        while self
            .state
            .compare_exchange_weak(0, -1, Ordering::SeqCst, Ordering::Acquire)
            .is_err()
        {
            hint::spin_loop();
        }
    }

    /// `WriteUnLock()`: releases the writer.
    pub fn write_unlock(&self) {
        self.state.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn readers_count_and_release() {
        let lock = RWLock::new();
        lock.read_lock();
        lock.read_lock();
        assert_eq!(2, lock.state.load(Ordering::SeqCst));
        lock.read_unlock();
        lock.read_unlock();
        assert_eq!(0, lock.state.load(Ordering::SeqCst));
    }

    #[test]
    fn writer_takes_and_releases_the_lock() {
        let lock = RWLock::new();
        lock.write_lock();
        assert_eq!(-1, lock.state.load(Ordering::SeqCst));
        lock.write_unlock();
        assert_eq!(0, lock.state.load(Ordering::SeqCst));
    }

    #[test]
    fn readers_and_writers_do_not_overlap() {
        let lock = Arc::new(RWLock::new());
        let writing = Arc::new(AtomicUsize::new(0));
        let reading = Arc::new(AtomicUsize::new(0));
        let mut threads = Vec::new();
        for i in 0..4 {
            let lock = Arc::clone(&lock);
            let writing = Arc::clone(&writing);
            let reading = Arc::clone(&reading);
            threads.push(thread::spawn(move || {
                for _ in 0..200 {
                    if i % 2 == 0 {
                        lock.write_lock();
                        assert_eq!(0, writing.fetch_add(1, Ordering::SeqCst));
                        assert_eq!(0, reading.load(Ordering::SeqCst));
                        writing.fetch_sub(1, Ordering::SeqCst);
                        lock.write_unlock();
                    } else {
                        lock.read_lock();
                        reading.fetch_add(1, Ordering::SeqCst);
                        assert_eq!(0, writing.load(Ordering::SeqCst));
                        reading.fetch_sub(1, Ordering::SeqCst);
                        lock.read_unlock();
                    }
                }
            }));
        }
        for thread in threads {
            assert!(thread.join().is_ok());
        }
        assert_eq!(0, lock.state.load(Ordering::SeqCst));
    }
}
