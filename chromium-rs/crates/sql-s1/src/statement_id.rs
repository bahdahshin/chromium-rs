// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/statement_id.h`.
//!
//! `StatementID` is a `StrongAlias` of a `(file name, line)` tuple. Equality and
//! ordering are those of the tuple, so the file names are compared by their text,
//! and the lines by their number.

/// `sql::StatementID`: the place in the source where a statement was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StatementId {
    file: &'static str,
    line: u32,
}

impl StatementId {
    /// `StatementID({file, line})`: a statement ID for `file` and `line`.
    pub const fn new(file: &'static str, line: u32) -> Self {
        Self { file, line }
    }
}

/// `SQL_FROM_HERE`: the [`StatementId`] of the line where it is written.
///
/// Two uses on the same line have the same ID, as in C++.
#[macro_export]
macro_rules! sql_from_here {
    () => {
        $crate::statement_id::StatementId::new(file!(), line!())
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes two strings with the same text that are not the same object.
    fn same_text_twice() -> (&'static str, &'static str) {
        let first: &'static str = "foo";
        let second: &'static str = Box::leak(String::from("foo").into_boxed_str());
        assert_ne!(first.as_ptr(), second.as_ptr());
        (first, second)
    }

    #[test]
    fn filename_compared_by_value() {
        let (filename1, filename2) = same_text_twice();
        let id1 = StatementId::new(filename1, 123);
        let id2 = StatementId::new(filename2, 123);
        // Despite being constructed from distinct pointers, the two statement IDs
        // compare equal.
        assert_eq!(id1, id2);
    }

    #[test]
    fn macros_on_same_line_compare_equal() {
        // This test documents a sharp edge. Ideally, these IDs would *not* be equal.
        assert_eq!(sql_from_here!(), sql_from_here!());
    }

    /// The statement IDs are logically (file, line) tuples, compared
    /// lexicographically. These are made on three consecutive lines.
    fn ids() -> (StatementId, StatementId, StatementId) {
        let id1 = sql_from_here!();
        let id2 = sql_from_here!();
        let id3 = sql_from_here!();
        (id1, id2, id3)
    }

    #[test]
    fn less_than() {
        let (id1, id2, id3) = ids();
        assert!(!(id1 < id1));
        assert!(!(id2 < id2));
        assert!(!(id3 < id3));
        assert!(id1 < id2);
        assert!(id1 < id3);
        assert!(id2 < id3);
        assert!(!(id2 < id1));
        assert!(!(id3 < id1));
        assert!(!(id3 < id2));
    }

    #[test]
    fn copy_constructor() {
        let (id1, id2, id3) = ids();
        let id2_copy = id2;
        assert!(!(id2_copy < id2));
        assert!(!(id2 < id2_copy));
        assert!(id1 < id2_copy);
        assert!(id2_copy < id3);
    }

    #[test]
    fn copy_assignment() {
        let (id1, id2, id3) = ids();
        let mut id2_copy = sql_from_here!();
        // The new ID should be different from ID2.
        assert!(id2_copy < id2 || id2 < id2_copy);
        id2_copy = id2;
        assert!(!(id2_copy < id2));
        assert!(!(id2 < id2_copy));
        assert!(id1 < id2_copy);
        assert!(id2_copy < id3);
    }
}
