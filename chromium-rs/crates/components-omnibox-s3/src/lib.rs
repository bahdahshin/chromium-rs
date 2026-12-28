// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of four pairs of files of Chromium:
//!
//! - `components/omnibox/browser/fusebox_action_mojom_traits.h` and `.cc`, in
//!   [`fusebox_action_mojom_traits`].
//! - `components/omnibox/composebox/contextual_search_mojom_traits.h` and `.cc`,
//!   in [`contextual_search_mojom_traits`], with its unit test.
//! - `components/feed/core/v2/stream_model/feature_tree.h` and `.cc`, in
//!   [`feature_tree`].
//! - `components/history/core/browser/visitsegment_database.h` and `.cc`, in
//!   [`visitsegment_database`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `mojo::EnumTraits` and `mojo::StructTraits` as C++ templates, and the
//!   generated serialization they plug into. Each specialization is a plain
//!   struct with `to_mojom` and `from_mojom` functions; see below.
//! - `DLOG(ERROR)` in the fallback of `EnumTraits::ToMojom` and
//!   `EnumTraits::FromMojom` for `InputType`. It only logs. The fallback value
//!   is returned in both cases.
//! - The `DCHECK`s of the feature tree and of the visit segment database are
//!   `debug_assert!`s.
//! - `GetLastInsertRowId()` is not a method of `DatabaseHost`. It is read with
//!   `SELECT last_insert_rowid()`, which returns the same value.
//! - `components/feed/core/v2/types.h`'s `ContentRevision` and the proto
//!   comparators `feed::ContentIdCompareFunctor` and `feed::ContentCompareFunctor`
//!   are taken from `components-feed-s1`, not ported here.
//!
//! ## Tests not ported
//!
//! - All 14 `TEST`s of `contextual_search_mojom_traits_unittest.cc` are ported.
//!   Three of them test a value that the C++ enum can hold but the Rust
//!   mojom enum cannot: `InputTypeInvalidMojomValue`,
//!   `ContextUploadStatusUnknownValue` and `ContextUploadErrorTypeUnknownValue`
//!   use the number 999 as a mojom value. The Rust mojom enums have no such
//!   value, so these tests check instead that `from_i32(999)` returns `None`.
//!   The wire layer rejects the number before the traits see it.
//! - The source tree has no unit test for `feature_tree.cc` or for
//!   `visitsegment_database.cc`. The tests of [`feature_tree`] and
//!   [`visitsegment_database`] were written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The generated mojom types are plain Rust values, not data views, so
//!   `StructTraits::Read` is `from_mojom`, and it returns `None` where the C++
//!   returns false. Reads that cannot fail in C++ cannot fail here either.
//! - A mojom enum value that the Rust type does not have cannot be built, so
//!   the fallback arms of the C++ `switch` statements that handle such values
//!   are not reachable. `InputType::ToMojom` keeps its fallback for numbers
//!   that the proto does not list.
//! - `base::IdTypeU32::Generator` is [`feature_tree::IdGenerator`]. The content
//!   map shares its revision generator with `Rc<RefCell<..>>`.
//! - `ContentMap::FindContent` returns an `Rc` to the content, not a pointer.
//!   A tree copied from a base tree stores that the base exists, instead of a
//!   pointer to it, since C++ only checks that pointer for null.
//! - `DumpStateForTesting` does not write the frame of a revision that has no
//!   content. The rest of the node is written as usual.
//! - `VisitSegmentDatabase` is a trait. Its `GetDB()` and the state of the C++
//!   class come from the implementor, as do the local time zone, the feature
//!   flags, the clock and the histograms, which C++ reads from globals.
//!   `QuerySegmentUsage` returns `PageUsageData` values, not `unique_ptr`s.
//! - `QuerySegmentUsage` sorts with a stable merge sort. The comparison is not
//!   transitive for scores within float epsilon of each other, and the merge
//!   sort does not panic on that. The order of exact ties can differ from
//!   `std::sort`.
//! - The title that is compared for deduplication is the first 10 UTF-16 code
//!   units, as in C++ `std::u16string::substr`.
//! - `ComputeSegmentName` returns a `String`. Its input is the canonical spec,
//!   which is ASCII.

pub mod contextual_search_mojom_traits;
pub mod feature_tree;
pub mod fusebox_action_mojom_traits;
pub mod visitsegment_database;
