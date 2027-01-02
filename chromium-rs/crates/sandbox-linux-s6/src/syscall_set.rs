// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/syscall_set.h` and `syscall_set.cc`.
//!
//! A set of system call numbers, valid or invalid, that can be iterated in
//! increasing order from 0 to 0xFFFFFFFF.

use crate::linux_syscall_ranges::{MAX_PUBLIC_SYSCALL, MIN_SYSCALL};

#[cfg(target_arch = "arm")]
use crate::linux_syscall_ranges::{
    MAX_PRIVATE_SYSCALL, MAX_SYSCALL, MIN_GHOST_SYSCALL, MIN_PRIVATE_SYSCALL,
};

/// An inclusive range of system call numbers.
#[derive(Clone, Copy, Debug)]
struct SyscallRange {
    first: u32,
    last: u32,
}

const VALID_SYSCALL_RANGES: &[SyscallRange] = &[
    // Up to MAX_PUBLIC_SYSCALL, which is MAX_SYSCALL on Intel architectures,
    // and leaves room for private system calls on ARM.
    SyscallRange {
        first: MIN_SYSCALL,
        last: MAX_PUBLIC_SYSCALL,
    },
    #[cfg(target_arch = "arm")]
    SyscallRange {
        first: MIN_PRIVATE_SYSCALL,
        last: MAX_PRIVATE_SYSCALL,
    },
    #[cfg(target_arch = "arm")]
    SyscallRange {
        first: MIN_GHOST_SYSCALL,
        last: MAX_SYSCALL,
    },
];

/// Which numbers a set contains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Set {
    All,
    ValidOnly,
    InvalidOnly,
}

/// A set of system call numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyscallSet {
    set: Set,
}

impl SyscallSet {
    const fn new(set: Set) -> Self {
        Self { set }
    }

    /// Returns a set that contains both valid and invalid system call numbers.
    pub const fn all() -> Self {
        Self::new(Set::All)
    }

    /// Returns a set that contains only valid system call numbers.
    pub const fn valid_only() -> Self {
        Self::new(Set::ValidOnly)
    }

    /// Returns a set that contains only invalid system call numbers. It omits
    /// the numbers in the middle of a range of invalid numbers.
    pub const fn invalid_only() -> Self {
        Self::new(Set::InvalidOnly)
    }

    /// Returns an iterator at the first number of the set.
    pub fn begin(&self) -> SyscallIterator {
        SyscallIterator::new(self.set, false)
    }

    /// Returns an iterator at the past-the-end position of the set.
    pub fn end(&self) -> SyscallIterator {
        SyscallIterator::new(self.set, true)
    }

    /// Returns whether `num` specifies a valid system call number.
    pub fn is_valid(num: u32) -> bool {
        VALID_SYSCALL_RANGES
            .iter()
            .any(|range| num >= range.first && num <= range.last)
    }
}

impl IntoIterator for SyscallSet {
    type Item = u32;
    type IntoIter = SyscallIterator;

    fn into_iter(self) -> SyscallIterator {
        self.begin()
    }
}

/// An iterator over a `SyscallSet`, `SyscallSet::Iterator` in C++.
#[derive(Clone, Copy, Debug)]
pub struct SyscallIterator {
    set: Set,
    done: bool,
    num: u32,
}

impl SyscallIterator {
    fn new(set: Set, done: bool) -> Self {
        let mut it = Self { set, done, num: 0 };
        // If the set doesn't contain 0, skip to the next element.
        let skip_kind = if SyscallSet::is_valid(it.num) {
            Set::InvalidOnly
        } else {
            Set::ValidOnly
        };
        if !done && it.set == skip_kind {
            it.advance();
        }
        it
    }

    /// Returns the system call number the iterator points at.
    ///
    /// The C++ `DCHECK(!done_)` is a `debug_assert!`. In a release build the
    /// last number that was stored is returned.
    pub fn value(&self) -> u32 {
        debug_assert!(!self.done);
        self.num
    }

    /// Moves to the next number, `operator++` in C++.
    pub fn advance(&mut self) {
        debug_assert!(!self.done);
        self.num = self.next_syscall();
        if self.num == 0 {
            self.done = true;
        }
    }

    /// Returns the next system call number after `num` in the set, or 0 if
    /// there is none.
    fn next_syscall(&self) -> u32 {
        let want_valid = self.set != Set::InvalidOnly;
        let want_invalid = self.set != Set::ValidOnly;
        let num = self.num;
        for range in VALID_SYSCALL_RANGES {
            if want_invalid && range.first > 0 && num < range.first - 1 {
                // Even when iterating invalid numbers, only the end points are
                // included, so skip directly to just before the next range.
                return range.first - 1;
            }
            if want_valid && num < range.first {
                return range.first;
            }
            if want_valid && num < range.last {
                return num + 1;
            }
            if want_invalid && num <= range.last {
                return range.last + 1;
            }
        }
        if want_invalid {
            // BPF programs only operate on unsigned quantities, so this walks
            // 0..=0xFFFFFFFF. The boundaries between signed and unsigned
            // values are returned explicitly, since the kernel may read system
            // call numbers as signed.
            if num < 0x7FFF_FFFF {
                return 0x7FFF_FFFF;
            }
            if num < 0x8000_0000 {
                return 0x8000_0000;
            }
            if num < 0xFFFF_FFFF {
                return 0xFFFF_FFFF;
            }
        }
        0
    }
}

impl PartialEq for SyscallIterator {
    /// Compares the position. The C++ version also checks that both iterators
    /// walk the same set, with a `DCHECK`; here a set mismatch is a `debug_assert!`.
    fn eq(&self, other: &Self) -> bool {
        debug_assert!(self.set == other.set);
        self.done == other.done && self.num == other.num
    }
}

impl Eq for SyscallIterator {}

impl Iterator for SyscallIterator {
    type Item = u32;

    /// Returns the current number and moves past it, as a range-based for
    /// loop does over the C++ iterator.
    fn next(&mut self) -> Option<u32> {
        if self.done {
            return None;
        }
        let num = self.value();
        self.advance();
        Some(num)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(set: SyscallSet) -> Vec<u32> {
        set.into_iter().collect()
    }

    /// Checks that the iterator produces every number of `[min, max]`.
    fn assert_range(min: u32, max: u32) {
        assert!(min < max);
        let mut prev = min.wrapping_sub(1);
        for sysnum in SyscallSet::all() {
            if sysnum >= min && sysnum <= max {
                assert_eq!(prev, sysnum.wrapping_sub(1));
                prev = sysnum;
            }
        }
        assert_eq!(prev, max);
    }

    fn sets() -> [SyscallSet; 2] {
        [SyscallSet::all(), SyscallSet::invalid_only()]
    }

    #[test]
    fn monotonous() {
        for set in sets() {
            let mut prev = 0;
            let mut have_prev = false;
            for sysnum in set {
                if have_prev {
                    assert!(sysnum > prev);
                } else if set == SyscallSet::all() {
                    // The iterator starts at 0.
                    assert_eq!(sysnum, 0);
                }
                prev = sysnum;
                have_prev = true;
            }
            // The iterator always ends with 0xFFFFFFFF.
            assert!(have_prev);
            assert_eq!(prev, 0xFFFF_FFFF);
        }
    }

    #[test]
    fn valid_syscall_ranges() {
        assert_range(MIN_SYSCALL, MAX_PUBLIC_SYSCALL);
        #[cfg(target_arch = "arm")]
        {
            assert_range(MIN_PRIVATE_SYSCALL, MAX_PRIVATE_SYSCALL);
            assert_range(MIN_GHOST_SYSCALL, MAX_SYSCALL);
        }
    }

    #[test]
    fn invalid_syscalls() {
        #[cfg(target_arch = "arm")]
        let expected: Vec<u32> = vec![
            MAX_PUBLIC_SYSCALL + 1,
            MIN_PRIVATE_SYSCALL - 1,
            MAX_PRIVATE_SYSCALL + 1,
            MIN_GHOST_SYSCALL - 1,
            MAX_SYSCALL + 1,
            0x7FFF_FFFF,
            0x8000_0000,
            0xFFFF_FFFF,
        ];
        #[cfg(not(target_arch = "arm"))]
        let expected: Vec<u32> = vec![
            MAX_PUBLIC_SYSCALL + 1,
            0x7FFF_FFFF,
            0x8000_0000,
            0xFFFF_FFFF,
        ];

        for set in sets() {
            let invalid: Vec<u32> = collect(set)
                .into_iter()
                .filter(|sysnum| !SyscallSet::is_valid(*sysnum))
                .collect();
            assert_eq!(invalid, expected);
        }
    }

    #[test]
    fn valid_only_is_only_valid() {
        for sysnum in SyscallSet::valid_only() {
            assert!(SyscallSet::is_valid(sysnum));
        }
    }

    #[test]
    fn invalid_only_is_only_invalid() {
        for sysnum in SyscallSet::invalid_only() {
            assert!(!SyscallSet::is_valid(sysnum));
        }
    }

    #[test]
    fn all_is_valid_only_plus_invalid_only() {
        let mut merged: Vec<u32> = collect(SyscallSet::valid_only());
        merged.extend(collect(SyscallSet::invalid_only()));
        merged.sort_unstable();
        assert_eq!(merged, collect(SyscallSet::all()));
    }
}
