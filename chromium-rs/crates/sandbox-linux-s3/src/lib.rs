// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's sandbox/linux/system_headers and net/base.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `sandbox/linux/system_headers/mips64_linux_syscalls.h`: the module
//!   [`mips64_linux_syscalls`] holds every `__NR_*` system call number of the
//!   header as a `u32` constant `NR_*`, computed from `NR_LINUX + offset`, and
//!   the table `ALL` with the C++ names.
//! - `net/base/priority_queue.h`: the module [`priority_queue`] holds
//!   `PriorityQueue<T>` and its `Pointer`.
//! - `net/base/pickle_traits.h`: the module [`pickle_traits`] holds the trait
//!   `PickleTraits`, its implementations for integers, `bool`, `Option`,
//!   `Vec`, the sets, lists and maps of `std`, arrays and tuples of up to twelve
//!   elements, and the macros
//!   `estimate_pickle_size!` and `impl_pickle_as_bytes!`.
//!
//! ## Not ported
//!
//! - `sandbox/linux/system_headers/mips64_linux_syscalls.h`: the `#if
//!   !defined(...)` guards, the `#error` for another architecture, the header
//!   guard and the copyright comment. `__NR_Linux` comes from `<asm/unistd.h>`,
//!   which is not in the source tree; the constant `NR_LINUX` is 5000, the value
//!   that `sandbox/linux/bpf_dsl/syscall_set.cc` checks for the MIPS N64 ABI.
//! - `net/base/pickle_traits.h`: the declarations of `WriteToPickle` and
//!   `ReadValueFromPickle`, which have no definition in this file. Use the
//!   methods of `PickleTraits` directly. The variable template `kPickleAsBytes`
//!   is the `impl_pickle_as_bytes!` macro, and the concept checks are the trait
//!   bounds. `ReadValuesFromPickle` and `ReadPickleInto` appear only in the
//!   comments of the header.
//! - `net/base/pickle_traits.h`: `std::string` is `Vec<u8>` and `std::u16string`
//!   is `Vec<u16>`, and `base::flat_set` and `base::flat_map` are not separate
//!   types: the sorted `BTreeSet` and `BTreeMap` write the same format.
//!   Tuples of more than twelve elements. The `WriteToPickle` and
//!   `ReadValueFromPickle` declarations and the concept checks are not
//!   separate items either, see above.
//! - `net/base/priority_queue.h`: the `DCHECK_CALLED_ON_VALID_THREAD` checks. The
//!   queue keeps no thread identity.
//!
//! ## Tests not ported
//!
//! - The C++ header `pickle_traits.h` has no unit tests. The tests of the module
//!   `pickle_traits` are written from the C++ code.
//! - `net/base/priority_queue_unittest.cc`: every test is ported in the module
//!   `tests` of `priority_queue.rs`, with the three queues of the C++
//!   parameter as a loop over the queue index: `AddAndClear`,
//!   `PointerComparison`, `FirstMinOrder`, `LastMinOrder`, `FirstMaxOrder`,
//!   `GetNextTowardsLastMinAndErase`, `GetPreviousTowardsFirstMaxAndErase`,
//!   `FirstMaxOrderErase`, `LastMaxOrderErase`, `EraseFromMiddle`,
//!   `InsertAtFront` and `FindIf`, with the same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - The queue is a slab of nodes with one doubly linked list for each priority.
//!   A [`priority_queue::Pointer`] is an index with a unique id, so a pointer to
//!   an erased value is never valid again, also after its slot is reused. The
//!   C++ checks that only in debug builds.
//! - Reading the value of a pointer is `PriorityQueue::value`, which returns
//!   `None` for a pointer that is not valid for the queue. The C++ `Pointer::value`
//!   has no queue, so it cannot check.
//! - `Erase`, `GetNextTowardsLastMin`, `GetPreviousTowardsFirstMax` and
//!   `Insert` panic when a precondition fails: a null or erased pointer, or a
//!   priority that is not below the number of priorities.
//! - `FindIf` takes a `Fn(&T) -> bool` and not a callback that takes `T` by value.
//! - `PickleTraits` has a default method that writes a sequence one value after
//!   another. `Vec<u8>` and the other integer types write one block of bytes, and
//!   an array writes each value on its own, as the C++ does. Sets and maps read
//!   each value on its own, and keep the first value of a key that comes twice,
//!   as `std::set::insert` and `std::map::insert` do. `HashSet` and `HashMap`
//!   write their values in the order of the hash table, which is not fixed.
//! - `Vec` reads its length as an `int` and rejects a negative length or one
//!   larger than the bytes that are left, before it reads any value.

pub mod mips64_linux_syscalls;
pub mod pickle_traits;
pub mod priority_queue;
