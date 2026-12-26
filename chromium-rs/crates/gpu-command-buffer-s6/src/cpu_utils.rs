// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! CPU checks and SIMD alignment. Ports `remoting/base/cpu_utils.{h,cc}`.

use std::cell::Cell;
use std::sync::OnceLock;

/// Supporting SSE3 is a requirement on x86, so 16 bytes is the baseline
/// alignment (matching SSE3 on x86 and NEON on ARM).
const DEFAULT_ALIGNMENT_BYTES: i32 = 16;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
const AVX2_ALIGNMENT_BYTES: i32 = 32;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
const AVX512_ALIGNMENT_BYTES: i32 = 64;

thread_local! {
    /// The alignment set by [`ScopedSimdMemoryAlignmentForTesting`], or 0. It is
    /// per thread, so that tests on other threads are not affected.
    static SIMD_ALIGNMENT_FOR_TESTING: Cell<i32> = const { Cell::new(0) };
}

/// Returns true if the CPU meets the minimum hardware requirements (SSE3 on
/// x86), otherwise false. Other architectures always return true.
pub fn is_cpu_supported() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        // x86 Chromium builds target SSE3. See crbug.com/1251642.
        if !std::is_x86_feature_detected!("sse3") {
            return false;
        }
    }
    true
}

/// Returns the alignment (16, 32, or 64) that the most efficient SIMD
/// instructions of this processor need. The result is the same for the life
/// of the process, unless a [`ScopedSimdMemoryAlignmentForTesting`] is alive on
/// this thread.
pub fn get_simd_memory_alignment() -> i32 {
    let for_testing = SIMD_ALIGNMENT_FOR_TESTING.with(Cell::get);
    if for_testing > 0 {
        return for_testing;
    }
    // The processor capabilities do not change while the process runs, so the
    // value is computed once.
    static ALIGNMENT: OnceLock<i32> = OnceLock::new();
    *ALIGNMENT.get_or_init(detect_alignment)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn detect_alignment() -> i32 {
    if std::is_x86_feature_detected!("avx512bw") {
        return AVX512_ALIGNMENT_BYTES;
    }
    if std::is_x86_feature_detected!("avx2") {
        return AVX2_ALIGNMENT_BYTES;
    }
    DEFAULT_ALIGNMENT_BYTES
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn detect_alignment() -> i32 {
    DEFAULT_ALIGNMENT_BYTES
}

/// Overrides the value that [`get_simd_memory_alignment`] returns on this
/// thread, for the life of this object, so that tests can exercise the 16, 32
/// and 64 byte paths. The previous value is restored when it is dropped.
pub struct ScopedSimdMemoryAlignmentForTesting {
    previous_alignment: i32,
}

impl ScopedSimdMemoryAlignmentForTesting {
    /// `alignment` must be a positive power of two.
    ///
    /// # Panics
    ///
    /// Panics if `alignment` is not a positive power of two (`CHECK` in C++).
    pub fn new(alignment: i32) -> Self {
        assert!(alignment > 0, "alignment must be positive");
        assert_eq!(
            alignment & (alignment - 1),
            0,
            "alignment must be a power of two"
        );
        let previous_alignment = SIMD_ALIGNMENT_FOR_TESTING.with(|value| value.replace(alignment));
        Self { previous_alignment }
    }
}

impl Drop for ScopedSimdMemoryAlignmentForTesting {
    fn drop(&mut self) {
        let previous = self.previous_alignment;
        SIMD_ALIGNMENT_FOR_TESTING.with(|value| value.set(previous));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_is_a_supported_value() {
        let alignment = get_simd_memory_alignment();
        assert!([16, 32, 64].contains(&alignment));
    }

    #[test]
    fn scoped_alignment_overrides_and_restores() {
        let before = get_simd_memory_alignment();
        {
            let _outer = ScopedSimdMemoryAlignmentForTesting::new(16);
            assert_eq!(get_simd_memory_alignment(), 16);
            {
                let _inner = ScopedSimdMemoryAlignmentForTesting::new(64);
                assert_eq!(get_simd_memory_alignment(), 64);
            }
            assert_eq!(get_simd_memory_alignment(), 16);
        }
        assert_eq!(get_simd_memory_alignment(), before);
    }

    #[test]
    fn scoped_alignment_accepts_32() {
        let _scoped = ScopedSimdMemoryAlignmentForTesting::new(32);
        assert_eq!(get_simd_memory_alignment(), 32);
    }

    #[test]
    #[should_panic]
    fn scoped_alignment_rejects_non_power_of_two() {
        let _scoped = ScopedSimdMemoryAlignmentForTesting::new(24);
    }

    #[test]
    #[should_panic]
    fn scoped_alignment_rejects_zero() {
        let _scoped = ScopedSimdMemoryAlignmentForTesting::new(0);
    }
}
