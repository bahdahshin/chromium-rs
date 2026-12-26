// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/page_number.h` and `printing/page_number.cc`.

use std::fmt;

use crate::page_range::{PageRange, PageRanges};
use crate::print_job_constants::K_INVALID_PAGE_INDEX;

/// `printing::PageNumber`: walks the pages of a document that are in the
/// given page ranges, in order.
///
/// The ranges are borrowed, as the C++ keeps a pointer to them, so they must
/// outlive the `PageNumber`.
#[derive(Clone, Copy, Debug)]
pub struct PageNumber<'a> {
    /// The page range to follow. `None` means all pages.
    ranges: Option<&'a PageRanges>,
    /// The next page to be printed. `K_INVALID_PAGE_INDEX` when not printing.
    page_number: u32,
    /// The index of the current range. `K_INVALID_PAGE_INDEX` when not used.
    page_range_index: u32,
    /// Total number of pages in the underlying document, including outside of
    /// the specified ranges.
    document_page_count: u32,
}

impl Default for PageNumber<'_> {
    /// `PageNumber()`: the `npos` value.
    fn default() -> Self {
        Self {
            ranges: None,
            page_number: K_INVALID_PAGE_INDEX,
            page_range_index: K_INVALID_PAGE_INDEX,
            document_page_count: 0,
        }
    }
}

impl<'a> PageNumber<'a> {
    /// `PageNumber(ranges, document_page_count)`: starts at the first page in
    /// the ranges, or at page 0 when there are no ranges.
    pub fn new(ranges: &'a PageRanges, document_page_count: u32) -> Self {
        let mut page = Self::default();
        page.init(ranges, document_page_count);
        page
    }

    /// `Init`: starts at the first page in the ranges or 0. Starts at `npos`
    /// if the ranges are empty and `document_page_count` is 0, or if the first
    /// range starts beyond the document.
    pub fn init(&mut self, ranges: &'a PageRanges, document_page_count: u32) {
        debug_assert!(document_page_count != 0);
        self.ranges = if ranges.is_empty() {
            None
        } else {
            Some(ranges)
        };
        self.document_page_count = document_page_count;
        match ranges.first() {
            Some(first) => {
                if first.from < document_page_count {
                    self.page_range_index = 0;
                    self.page_number = first.from;
                } else {
                    self.page_range_index = K_INVALID_PAGE_INDEX;
                    self.page_number = K_INVALID_PAGE_INDEX;
                }
            }
            None => {
                self.page_range_index = K_INVALID_PAGE_INDEX;
                self.page_number = 0;
            }
        }
    }

    /// `ToUint`: the current page number.
    pub fn to_uint(&self) -> u32 {
        debug_assert!(*self == Self::npos() || self.page_number < self.document_page_count);
        self.page_number
    }

    /// `operator++`: moves to the next page in the series, or to `npos` after
    /// the last page. Returns the new page number.
    pub fn increment(&mut self) -> u32 {
        self.page_number = self.page_number.wrapping_add(1);
        if self.page_number >= self.document_page_count {
            // Finished.
            *self = Self::npos();
        } else if self.is_past_current_range() {
            debug_assert!(self.range_count() <= i32::MAX as usize);
            self.page_range_index = self.page_range_index.wrapping_add(1);
            match self.current_range() {
                None => {
                    // Finished.
                    *self = Self::npos();
                }
                Some(next) => {
                    self.page_number = next.from;
                    if self.page_number >= self.document_page_count {
                        // Finished.
                        *self = Self::npos();
                    }
                }
            }
        }
        self.to_uint()
    }

    /// `PageNumber::npos()`: the end of a series.
    pub fn npos() -> PageNumber<'static> {
        PageNumber::default()
    }

    /// `GetPages`: all pages that the given ranges cover, up to and including
    /// page `document_page_count - 1`.
    pub fn get_pages(mut ranges: PageRanges, document_page_count: u32) -> Vec<u32> {
        PageRange::normalize(&mut ranges);
        const K_MAX_NUMBER_OF_PAGES: u32 = 100_000;
        let page_count = document_page_count.min(K_MAX_NUMBER_OF_PAGES);
        let mut printed_pages = Vec::with_capacity(page_count as usize);
        let mut page_number = PageNumber::new(&ranges, page_count);
        while page_number != Self::npos() {
            printed_pages.push(page_number.to_uint());
            page_number.increment();
        }
        printed_pages
    }

    /// The range that `page_range_index` points to, when there are ranges.
    fn current_range(&self) -> Option<&'a PageRange> {
        let ranges = self.ranges?;
        ranges.get(self.page_range_index as usize)
    }

    /// Whether the current page is after the end of the current range.
    fn is_past_current_range(&self) -> bool {
        self.current_range()
            .is_some_and(|range| self.page_number > range.to)
    }

    fn range_count(&self) -> usize {
        self.ranges.map_or(0, |r| r.len())
    }
}

/// Equality compares only the current page number and range index, so that
/// `page != PageNumber::npos()` works.
impl PartialEq for PageNumber<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.page_number == other.page_number && self.page_range_index == other.page_range_index
    }
}

impl Eq for PageNumber<'_> {}

impl fmt::Display for PageNumber<'_> {
    /// `operator<<`: writes the page number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_uint())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count() {
        let ranges = PageRanges::new();
        let mut page = PageNumber::default();
        assert_eq!(PageNumber::npos(), page);

        page.init(&ranges, 3);
        assert_eq!(0, page.to_uint());
        assert_ne!(PageNumber::npos(), page);

        page.increment();
        assert_eq!(1, page.to_uint());
        assert_ne!(PageNumber::npos(), page);

        let mut page_copy = page;
        assert_eq!(1, page_copy.to_uint());
        assert_eq!(1, page.to_uint());

        page.increment();
        assert_eq!(1, page_copy.to_uint());
        assert_eq!(2, page.to_uint());

        page.increment();
        assert_eq!(PageNumber::npos(), page);

        page.increment();
        assert_eq!(PageNumber::npos(), page);
        page_copy.increment();
        assert_eq!(2, page_copy.to_uint());
    }

    #[test]
    fn get_pages() {
        let ranges: PageRanges = vec![
            PageRange { from: 5, to: 6 },
            PageRange { from: 0, to: 2 },
            PageRange { from: 9, to: 9 },
            PageRange {
                from: 11,
                to: 10000,
            },
        ];
        assert_eq!(
            PageNumber::get_pages(ranges.clone(), 8),
            vec![0, 1, 2, 5, 6]
        );
        assert_eq!(
            PageNumber::get_pages(ranges, 13),
            vec![0, 1, 2, 5, 6, 9, 11, 12]
        );
        assert_eq!(PageNumber::get_pages(Vec::new(), 5), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn get_pages_out_of_range() {
        let ranges: PageRanges = vec![PageRange { from: 7, to: 8 }];
        assert!(PageNumber::get_pages(ranges, 7).is_empty());
    }
}
