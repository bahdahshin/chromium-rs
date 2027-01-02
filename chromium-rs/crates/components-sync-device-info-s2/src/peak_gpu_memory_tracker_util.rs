// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/resources/peak_gpu_memory_tracker_util.h` and `.cc`:
//! sequence numbers for peak GPU memory requests. Browser process numbers are
//! even, GPU process numbers are odd, so the two never overlap.
//!
//! The generators are one per process, as the C++ statics are. They are
//! atomics, so that the counters are shared by every thread.

use std::sync::atomic::{AtomicU32, Ordering};

/// `viz::SequenceLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceLocation {
    /// `kBrowserProcess`.
    BrowserProcess,
    /// `kGpuProcess`.
    GpuProcess,
}

static SEQUENCE_NUM_GENERATOR_BROWSER: AtomicU32 = AtomicU32::new(0);
static SEQUENCE_NUM_GENERATOR_GPU: AtomicU32 = AtomicU32::new(0);

/// `GetNextSequenceNumber(SequenceLocation location)`.
///
/// The counter wraps at 32 bits, as the C++ `uint32_t` does. The shift
/// drops the top bit, as it does in C++.
pub fn get_next_sequence_number(location: SequenceLocation) -> u32 {
    match location {
        // Browser process uses even numbers.
        SequenceLocation::BrowserProcess => {
            SEQUENCE_NUM_GENERATOR_BROWSER.fetch_add(1, Ordering::SeqCst) << 1
        }
        // GPU process uses odd numbers.
        SequenceLocation::GpuProcess => {
            (SEQUENCE_NUM_GENERATOR_GPU.fetch_add(1, Ordering::SeqCst) << 1) | 1
        }
    }
}

/// `SetSequenceNumberGeneratorForTesting`.
pub fn set_sequence_number_generator_for_testing(
    sequence_num_generator: u32,
    location: SequenceLocation,
) {
    match location {
        SequenceLocation::BrowserProcess => {
            SEQUENCE_NUM_GENERATOR_BROWSER.store(sequence_num_generator, Ordering::SeqCst)
        }
        SequenceLocation::GpuProcess => {
            SEQUENCE_NUM_GENERATOR_GPU.store(sequence_num_generator, Ordering::SeqCst)
        }
    }
}

/// `GetPeakMemoryUsageRequestLocation`: an odd `sequence_num` is from the
/// GPU process, an even one from the browser process.
pub fn get_peak_memory_usage_request_location(sequence_num: u32) -> SequenceLocation {
    if sequence_num & 1 != 0 {
        SequenceLocation::GpuProcess
    } else {
        SequenceLocation::BrowserProcess
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // The generators are process-wide, so these tests run one at a time.
    static GENERATOR_LOCK: Mutex<()> = Mutex::new(());

    fn check_next_sequence_numbers(start: u32, location: SequenceLocation) {
        let _guard = GENERATOR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_sequence_number_generator_for_testing(start, location);
        let sequence_num_1 = get_next_sequence_number(location);
        assert_eq!(
            get_peak_memory_usage_request_location(sequence_num_1),
            location
        );
        let sequence_num_2 = get_next_sequence_number(location);
        assert_eq!(
            get_peak_memory_usage_request_location(sequence_num_2),
            location
        );
        let sequence_num_3 = get_next_sequence_number(location);
        assert_eq!(
            get_peak_memory_usage_request_location(sequence_num_3),
            location
        );
        assert!(sequence_num_1 != sequence_num_2);
        assert!(sequence_num_1 != sequence_num_3);
        assert!(sequence_num_2 != sequence_num_3);
        set_sequence_number_generator_for_testing(0, location);
    }

    #[test]
    fn next_sequence_number_browser() {
        check_next_sequence_numbers(1_234_567, SequenceLocation::BrowserProcess);
    }

    #[test]
    fn next_sequence_number_gpu() {
        check_next_sequence_numbers(1_234_567, SequenceLocation::GpuProcess);
    }

    #[test]
    fn sequence_number_generator_zero() {
        check_next_sequence_numbers(0, SequenceLocation::BrowserProcess);
        check_next_sequence_numbers(0, SequenceLocation::GpuProcess);
    }

    #[test]
    fn sequence_number_generator_int_max() {
        check_next_sequence_numbers(i32::MAX as u32, SequenceLocation::BrowserProcess);
        check_next_sequence_numbers(i32::MAX as u32, SequenceLocation::GpuProcess);
    }

    #[test]
    fn browser_numbers_are_even_and_gpu_numbers_are_odd() {
        let _guard = GENERATOR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_sequence_number_generator_for_testing(5, SequenceLocation::BrowserProcess);
        set_sequence_number_generator_for_testing(5, SequenceLocation::GpuProcess);
        assert_eq!(
            get_next_sequence_number(SequenceLocation::BrowserProcess),
            10
        );
        assert_eq!(get_next_sequence_number(SequenceLocation::GpuProcess), 11);
        assert_eq!(
            get_peak_memory_usage_request_location(10),
            SequenceLocation::BrowserProcess
        );
        assert_eq!(
            get_peak_memory_usage_request_location(11),
            SequenceLocation::GpuProcess
        );
        set_sequence_number_generator_for_testing(0, SequenceLocation::BrowserProcess);
        set_sequence_number_generator_for_testing(0, SequenceLocation::GpuProcess);
    }
}
