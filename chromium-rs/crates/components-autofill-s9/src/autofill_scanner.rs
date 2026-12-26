// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/form_parsing/autofill_scanner.{h,cc}`.
//!
//! The C++ iterators into the field span are indices here. An index equal to
//! the number of fields is the end of the stream, as `end()` is in C++.

use components_autofill_s8::form_field_data::FormFieldData;

/// `AutofillScanner`: a helper for parsing a stream of [`FormFieldData`]s with
/// lookahead. The scanner considers only the fields for which `is_relevant` is
/// true.
pub struct AutofillScanner<'a> {
    is_relevant: fn(&FormFieldData) -> bool,
    fields: &'a [FormFieldData],
    /// The current position in the stream. Equal to `fields.len()` at the end.
    cursor: usize,
}

/// `AutofillScanner::Position`: a saved position, see [`AutofillScanner::get_position`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    cursor: usize,
}

impl<'a> AutofillScanner<'a> {
    /// `AutofillScanner(fields, is_relevant)`.
    pub fn new(fields: &'a [FormFieldData], is_relevant: fn(&FormFieldData) -> bool) -> Self {
        let mut scanner = Self {
            is_relevant,
            fields,
            cursor: 0,
        };
        scanner.cursor = scanner.skip_forward(0);
        scanner
    }

    /// Whether the field at `index` exists and is relevant.
    fn is_relevant_at(&self, index: usize) -> bool {
        self.fields
            .get(index)
            .is_some_and(|field| (self.is_relevant)(field))
    }

    /// `SkipBackward`: the last relevant field at or before `index`, or the end
    /// if there is none.
    fn skip_backward(&self, mut index: usize) -> usize {
        while index > 0 && !self.is_relevant_at(index) {
            index -= 1;
        }
        if self.is_relevant_at(index) {
            index
        } else {
            self.fields.len()
        }
    }

    /// `SkipForward`: the first relevant field at or after `index`, or the end.
    fn skip_forward(&self, mut index: usize) -> usize {
        while let Some(field) = self.fields.get(index) {
            if (self.is_relevant)(field) {
                break;
            }
            index += 1;
        }
        index
    }

    /// `Advance()`: moves the cursor by one relevant field.
    ///
    /// # Panics
    ///
    /// Panics at the end of the stream, as the C++ `CHECK` does.
    pub fn advance(&mut self) {
        assert!(!self.is_end(), "Advance() called at the end of the stream");
        self.cursor = self.skip_forward(self.cursor + 1);
    }

    /// `Cursor()`: the current field in the stream.
    ///
    /// # Panics
    ///
    /// Panics at the end of the stream, or if the cursor is on a field that is
    /// not relevant, as the C++ `CHECK`s do.
    pub fn cursor(&self) -> &'a FormFieldData {
        assert!(!self.is_end(), "Cursor() called at the end of the stream");
        match self.fields.get(self.cursor) {
            Some(field) if (self.is_relevant)(field) => field,
            _ => panic!("the cursor is on a field that is not relevant"),
        }
    }

    /// `Predecessor()`: the field before the cursor, or `None` if there is none.
    ///
    /// # Panics
    ///
    /// Panics at the end of the stream, or if the cursor is on a field that is
    /// not relevant, as the C++ `CHECK`s do.
    pub fn predecessor(&self) -> Option<&'a FormFieldData> {
        assert!(
            !self.is_end(),
            "Predecessor() called at the end of the stream"
        );
        assert!(
            self.is_relevant_at(self.cursor),
            "the cursor is on a field that is not relevant"
        );
        if self.cursor == 0 {
            return None;
        }
        let index = self.skip_backward(self.cursor - 1);
        if index == self.fields.len() {
            return None;
        }
        self.fields.get(index)
    }

    /// `IsEnd()`: whether the cursor has reached the end of the stream.
    pub fn is_end(&self) -> bool {
        self.cursor == self.fields.len()
    }

    /// `GetPosition()`: the current position, which [`AutofillScanner::restore`]
    /// can return to.
    pub fn get_position(&self) -> Position {
        Position {
            cursor: self.cursor,
        }
    }

    /// `Restore(position)`.
    pub fn restore(&mut self, position: Position) {
        self.cursor = self.skip_forward(position.cursor);
    }

    /// `GetOffset()`: the distance from the beginning, in relevant fields.
    ///
    /// The C++ takes linear time, and so does this.
    pub fn get_offset(&self) -> usize {
        let mut position = 0;
        let mut index = self.skip_forward(0);
        while index != self.cursor {
            index = self.skip_forward(index + 1);
            position += 1;
        }
        position
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s3::unique_ids::FieldRendererId;

    fn make_fields(num_fields: usize) -> Vec<FormFieldData> {
        (0..num_fields)
            .map(|i| {
                let mut field = FormFieldData::new();
                field.set_renderer_id(FieldRendererId::new(i as u64));
                field
            })
            .collect()
    }

    fn renderer_index(field: &FormFieldData) -> u64 {
        field.renderer_id().value()
    }

    fn same(a: &FormFieldData, b: &FormFieldData) -> bool {
        std::ptr::eq(a, b)
    }

    #[test]
    fn advance() {
        let fields = make_fields(4);
        let mut scanner = AutofillScanner::new(&fields, |_| true);
        assert!(!scanner.is_end());
        assert!(scanner.predecessor().is_none());
        assert!(same(scanner.cursor(), &fields[0]));
        scanner.advance();
        assert!(!scanner.is_end());
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[0]
        ));
        assert!(same(scanner.cursor(), &fields[1]));
        scanner.advance();
        assert!(!scanner.is_end());
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[1]
        ));
        assert!(same(scanner.cursor(), &fields[2]));
        scanner.advance();
        assert!(!scanner.is_end());
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[2]
        ));
        assert!(same(scanner.cursor(), &fields[3]));
        scanner.advance();
        assert!(scanner.is_end());
    }

    #[test]
    fn advance_with_filter_skip_all() {
        let fields = make_fields(8);
        let scanner = AutofillScanner::new(&fields, |_| false);
        assert!(scanner.is_end());
    }

    #[test]
    fn advance_with_filter_skip_first() {
        let fields = make_fields(4);
        let mut scanner = AutofillScanner::new(&fields, |field| renderer_index(field) % 2 == 1);
        assert!(!scanner.is_end());
        assert!(scanner.predecessor().is_none());
        assert!(same(scanner.cursor(), &fields[1]));
        scanner.advance();
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[1]
        ));
        assert!(same(scanner.cursor(), &fields[3]));
        scanner.advance();
        assert!(scanner.is_end());
    }

    #[test]
    fn advance_with_filter_skip_last() {
        let fields = make_fields(4);
        let mut scanner =
            AutofillScanner::new(&fields, |field| renderer_index(field).is_multiple_of(2));
        assert!(!scanner.is_end());
        assert!(scanner.predecessor().is_none());
        assert!(same(scanner.cursor(), &fields[0]));
        scanner.advance();
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[0]
        ));
        assert!(same(scanner.cursor(), &fields[2]));
        scanner.advance();
        assert!(scanner.is_end());
    }

    #[test]
    fn advance_with_filter_skip_first_and_last() {
        let fields = make_fields(8);
        let mut scanner = AutofillScanner::new(&fields, |field| {
            let index = renderer_index(field);
            (3..=5).contains(&index)
        });
        assert!(!scanner.is_end());
        assert!(scanner.predecessor().is_none());
        assert!(same(scanner.cursor(), &fields[3]));
        scanner.advance();
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[3]
        ));
        assert!(same(scanner.cursor(), &fields[4]));
        scanner.advance();
        assert!(same(
            scanner.predecessor().expect("predecessor"),
            &fields[4]
        ));
        assert!(same(scanner.cursor(), &fields[5]));
        scanner.advance();
        assert!(scanner.is_end());
    }

    #[test]
    fn restore() {
        let fields = make_fields(3);
        let mut scanner = AutofillScanner::new(&fields, |_| true);
        scanner.advance();
        assert!(same(scanner.cursor(), &fields[1]));
        let position = scanner.get_position();
        scanner.advance();
        scanner.advance();
        scanner.restore(position);
        assert!(same(scanner.cursor(), &fields[1]));
    }

    #[test]
    fn get_offset() {
        let fields = make_fields(8);
        let mut scanner = AutofillScanner::new(&fields, |field| renderer_index(field) % 2 == 1);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        assert_eq!(scanner.get_offset(), 3);
    }
}
