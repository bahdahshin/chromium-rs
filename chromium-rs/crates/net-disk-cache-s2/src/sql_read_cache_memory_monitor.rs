// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_read_cache_memory_monitor.h` and `.cc`.
//!
//! `SqlReadCacheMemoryMonitor` is shared between threads, so it is an `Arc`
//! and its count is atomic. `MonitoredVectorIOBuffer` gives its bytes back to
//! the monitor when it is dropped.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use net_base_s4::io_buffer::IOBuffer;

/// `SqlReadCacheMemoryMonitor`: limits the bytes that are held for reads.
#[derive(Debug)]
pub struct SqlReadCacheMemoryMonitor {
    max_size: i64,
    current_size: AtomicI64,
}

impl SqlReadCacheMemoryMonitor {
    /// `SqlReadCacheMemoryMonitor(int64_t max_size)`.
    pub fn new(max_size: i64) -> Self {
        Self {
            max_size,
            current_size: AtomicI64::new(0),
        }
    }

    /// `Allocate`: tries to take `size` bytes. Returns false if that would go
    /// over the limit.
    pub fn allocate(&self, size: i32) -> bool {
        let size = i64::from(size);
        let mut current = self.current_size.load(Ordering::Relaxed);
        loop {
            if current + size > self.max_size {
                return false;
            }
            match self.current_size.compare_exchange_weak(
                current,
                current + size,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return true,
                Err(actual) => current = actual,
            }
        }
    }

    /// `ReleaseBytes`: gives back `size` bytes.
    pub fn release_bytes(&self, size: i32) {
        self.current_size
            .fetch_sub(i64::from(size), Ordering::Relaxed);
    }
}

/// `MonitoredVectorIOBuffer`: an IO buffer whose bytes are counted by a
/// monitor until it is dropped.
#[derive(Debug)]
pub struct MonitoredVectorIOBuffer {
    monitor: Option<Arc<SqlReadCacheMemoryMonitor>>,
    vector: Vec<u8>,
}

impl MonitoredVectorIOBuffer {
    /// `MonitoredVectorIOBuffer(size_t size, monitor)`: `size` zero bytes.
    pub fn new_zeroed(size: usize, monitor: Option<Arc<SqlReadCacheMemoryMonitor>>) -> Self {
        Self {
            monitor,
            vector: vec![0; size],
        }
    }

    /// `MonitoredVectorIOBuffer(base::span<const uint8_t> data, monitor)`: a
    /// copy of `data`.
    pub fn from_span(data: &[u8], monitor: Option<Arc<SqlReadCacheMemoryMonitor>>) -> Self {
        Self {
            monitor,
            vector: data.to_vec(),
        }
    }
}

impl IOBuffer for MonitoredVectorIOBuffer {
    fn span(&self) -> &[u8] {
        &self.vector
    }
}

impl Drop for MonitoredVectorIOBuffer {
    /// `~MonitoredVectorIOBuffer`. A length above the `int` range is counted
    /// as the largest `int`.
    fn drop(&mut self) {
        if let Some(monitor) = &self.monitor {
            let len = i32::try_from(self.vector.len()).unwrap_or(i32::MAX);
            monitor.release_bytes(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocate_within_limit() {
        let monitor = SqlReadCacheMemoryMonitor::new(100);
        assert!(monitor.allocate(60));
        assert!(monitor.allocate(40));
        assert!(!monitor.allocate(1));
        monitor.release_bytes(40);
        assert!(monitor.allocate(40));
    }

    #[test]
    fn buffer_releases_bytes_on_drop() {
        let monitor = Arc::new(SqlReadCacheMemoryMonitor::new(10));
        assert!(monitor.allocate(4));
        {
            let buffer = MonitoredVectorIOBuffer::from_span(&[1, 2, 3, 4], Some(monitor.clone()));
            assert_eq!(buffer.span(), &[1, 2, 3, 4]);
            assert_eq!(buffer.size(), 4);
        }
        assert!(monitor.allocate(10));
    }

    #[test]
    fn zeroed_buffer_without_monitor() {
        let buffer = MonitoredVectorIOBuffer::new_zeroed(3, None);
        assert_eq!(buffer.span(), &[0, 0, 0]);
    }
}
