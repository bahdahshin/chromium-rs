// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fileapi/file_accumulator.{h,cc}`.
//!
//! The C++ keeps the files in a binary heap and sorts them with
//! `std::sort_heap` when `get` is first called. The heap functions below follow
//! the libstdc++ algorithms step for step, so files that compare equal end up
//! in the same order as in the C++.

use chrome_browser_s22::recent_file::{RecentFile, RecentFileComparator};

/// Keeps the `max_capacity` most recent files.
pub struct FileAccumulator {
    /// The maximum number of recent files kept in this cache.
    max_capacity: usize,
    /// Whether the accumulator is in the sealed state.
    sealed: bool,
    /// The heap, and after sealing, the files in sorted order.
    files: Vec<RecentFile>,
}

impl FileAccumulator {
    /// Creates an accumulator with the given capacity. The capacity limits the
    /// maximum number of files that can be added with `add`.
    #[must_use]
    pub fn new(max_capacity: usize) -> Self {
        Self {
            max_capacity,
            sealed: false,
            files: Vec::new(),
        }
    }

    /// Adds a single file. Returns whether the file was added: a file is not
    /// added once the accumulator is sealed.
    pub fn add(&mut self, file: &RecentFile) -> bool {
        if self.sealed {
            return false;
        }
        self.files.push(file.clone());
        let last = self.files.len() - 1;
        let value = self.files[last].clone();
        push_heap(&mut self.files, last, 0, value, &comparator);
        if self.files.len() > self.max_capacity {
            pop_heap(&mut self.files, &comparator);
            self.files.pop();
        }
        true
    }

    /// Returns the content of the accumulator. The first call seals it and
    /// sorts the heap into a vector. Later calls return the same vector.
    pub fn get(&mut self) -> &[RecentFile] {
        if !self.sealed {
            self.sealed = true;
            sort_heap(&mut self.files, &comparator);
        }
        &self.files
    }

    /// The maximum number of recent files that can be stored in this cache.
    #[must_use]
    pub fn max_capacity(&self) -> usize {
        self.max_capacity
    }
}

/// `RecentFileComparator()(a, b)`: whether `a` is before `b`.
fn comparator(a: &RecentFile, b: &RecentFile) -> bool {
    RecentFileComparator.compare(a, b)
}

/// `std::__push_heap`: moves the value at `hole` up the heap, not above
/// `top`. The value is given by `value`, which is the element at `hole`.
fn push_heap(
    first: &mut [RecentFile],
    mut hole: usize,
    top: usize,
    value: RecentFile,
    comp: &dyn Fn(&RecentFile, &RecentFile) -> bool,
) {
    while hole > top {
        let parent = (hole - 1) / 2;
        if !comp(&first[parent], &value) {
            break;
        }
        first[hole] = first[parent].clone();
        hole = parent;
    }
    first[hole] = value;
}

/// `std::__adjust_heap`: moves `value` down from `hole` over a heap of `len`
/// elements, then up again with `push_heap`.
fn adjust_heap(
    first: &mut [RecentFile],
    mut hole: usize,
    len: usize,
    value: RecentFile,
    comp: &dyn Fn(&RecentFile, &RecentFile) -> bool,
) {
    let top = hole;
    let mut second_child = hole;
    while second_child < len.saturating_sub(1) / 2 {
        second_child = 2 * (second_child + 1);
        if comp(&first[second_child], &first[second_child - 1]) {
            second_child -= 1;
        }
        first[hole] = first[second_child].clone();
        hole = second_child;
    }
    if len >= 2 && len.is_multiple_of(2) && second_child == (len - 2) / 2 {
        second_child = 2 * (second_child + 1);
        first[hole] = first[second_child - 1].clone();
        hole = second_child - 1;
    }
    push_heap(first, hole, top, value, comp);
}

/// `std::pop_heap` over the whole slice.
fn pop_heap(first: &mut [RecentFile], comp: &dyn Fn(&RecentFile, &RecentFile) -> bool) {
    let len = first.len();
    if len == 0 {
        return;
    }
    let value = first[len - 1].clone();
    first[len - 1] = first[0].clone();
    adjust_heap(first, 0, len - 1, value, comp);
}

/// `std::sort_heap`: turns a heap into a sorted range.
fn sort_heap(first: &mut [RecentFile], comp: &dyn Fn(&RecentFile, &RecentFile) -> bool) {
    let mut end = first.len();
    while end > 1 {
        end -= 1;
        let value = first[end].clone();
        first[end] = first[0].clone();
        adjust_heap(&mut first[..end], 0, end, value, comp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use storage_browser_s1::file_path::FilePath;
    use storage_browser_s1::file_system_types::FileSystemType;
    use storage_browser_s1::file_system_url::FileSystemURL;
    use storage_browser_s1::storage_key::default_storage_key;

    fn make_recent_file(name: &str, last_modified: Time) -> RecentFile {
        let url = FileSystemURL::create_for_test_with_key(
            default_storage_key(),
            FileSystemType::Local,
            &FilePath::from_utf8_unsafe(name),
        );
        RecentFile::new(url, last_modified)
    }

    fn at_minutes(minutes: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_micros(minutes * 60_000_000)
    }

    fn same_file(a: &RecentFile, b: &RecentFile) -> bool {
        a.url() == b.url() && a.last_modified() == b.last_modified()
    }

    #[test]
    fn add_get() {
        let now = at_minutes(100);
        let a_file = make_recent_file("a.jpg", now);
        let b_file = make_recent_file("b.jpg", now);
        let mut acc = FileAccumulator::new(10);
        assert!(acc.add(&a_file));
        let content = acc.get();
        assert_eq!(content.len(), 1);
        assert!(same_file(&content[0], &a_file));
        assert!(!acc.add(&b_file));
    }

    #[test]
    fn capacity_and_order() {
        let now = at_minutes(100);
        let mut acc = FileAccumulator::new(2);
        // a.jpg is the most recently modified, then c.jpg, then b.jpg.
        assert!(acc.add(&make_recent_file(
            "a.jpg",
            now - TimeDelta::from_micros(60_000_000)
        )));
        assert!(acc.add(&make_recent_file(
            "b.jpg",
            now - TimeDelta::from_micros(300_000_000)
        )));
        assert!(acc.add(&make_recent_file(
            "c.jpg",
            now - TimeDelta::from_micros(120_000_000)
        )));
        let content_1: Vec<RecentFile> = acc.get().to_vec();
        assert_eq!(content_1.len(), 2);
        assert_eq!(content_1[0].url().path().value(), b"a.jpg");
        assert_eq!(content_1[1].url().path().value(), b"c.jpg");
        assert!(!acc.add(&make_recent_file(
            "d.jpg",
            now - TimeDelta::from_micros(180_000_000)
        )));
        let content_2 = acc.get();
        assert_eq!(content_2.len(), content_1.len());
        for (a, b) in content_2.iter().zip(content_1.iter()) {
            assert!(same_file(a, b));
        }
    }

    #[test]
    fn keeps_the_newest_files_in_order() {
        let now = at_minutes(1000);
        let mut acc = FileAccumulator::new(3);
        for minute in [5, 1, 9, 3, 7, 2, 8, 4, 6, 0] {
            let name = format!("f{minute}.jpg");
            acc.add(&make_recent_file(
                &name,
                now - TimeDelta::from_micros(minute * 60_000_000),
            ));
        }
        let names: Vec<Vec<u8>> = acc
            .get()
            .iter()
            .map(|f| f.url().path().value().to_vec())
            .collect();
        assert_eq!(
            names,
            vec![b"f0.jpg".to_vec(), b"f1.jpg".to_vec(), b"f2.jpg".to_vec()]
        );
    }

    #[test]
    fn max_capacity_is_reported() {
        assert_eq!(FileAccumulator::new(7).max_capacity(), 7);
    }
}
