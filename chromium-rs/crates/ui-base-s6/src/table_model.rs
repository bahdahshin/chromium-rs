// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::TableModel`, `ui::TableColumn` and `ui::TableModelObserver`: the data
//! of a table view. Port of `ui/base/models/table_model.{h,cc}` and the
//! interface of `ui/base/models/table_model_observer.h`.
//!
//! Text is `std::u16string` in C++, so it is `Vec<u16>` here, which keeps
//! unpaired surrogates. The ICU collator is not in the tree: the caller
//! creates it for a locale and gives it to [`create_collator`], as the C++
//! `TableView` does, and the comparison uses
//! [`ui_base_s5::l10n_util_collator::Collator`].
//!
//! The C++ `l10n_util::GetStringUTF16(id)` is the trait [`ResourceStrings`].

use std::cmp::Ordering;
use std::sync::{Arc, Mutex};

use ui_base_s1::image_model::ImageModel;
use ui_base_s5::l10n_util_collator::Collator;
use ui_gfx_s6::text_constants::ElideBehavior;

/// `ui::TableModelObserver`: told when the rows of a model change.
pub trait TableModelObserver {
    /// The whole model changed.
    fn on_model_changed(&self);

    /// The rows from `start` to `start + length` changed.
    fn on_items_changed(&self, start: usize, length: usize);

    /// Rows were added from `start` to `start + length`.
    fn on_items_added(&self, start: usize, length: usize);

    /// Rows were removed from `start` to `start + length`.
    fn on_items_removed(&self, start: usize, length: usize);

    /// Rows were moved. Does nothing by default, as in the C++.
    fn on_items_moved(&self, _old_start: usize, _length: usize, _new_start: usize) {}
}

/// The text of a resource, which is `l10n_util::GetStringUTF16(id)` in C++.
pub trait ResourceStrings {
    /// The UTF-16 text of the string resource `id`.
    fn get_string_utf16(&self, id: i32) -> Vec<u16>;
}

/// The collator that [`TableModel::compare_values`] uses. One per process, set
/// by [`create_collator`] and cleared by [`clear_collator`].
static COLLATOR: Mutex<Option<Arc<dyn Collator + Send + Sync>>> = Mutex::new(None);

/// `TableModel::CreateCollator`: sets the collator for the process. The C++
/// `PassKey<views::TableView>` restricts the call to the table view, which is
/// a caller rule here.
///
/// # Panics
///
/// Panics if a collator is already set.
pub fn create_collator(collator: Arc<dyn Collator + Send + Sync>) {
    let mut slot = COLLATOR
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    assert!(slot.is_none(), "the collator is already created");
    *slot = Some(collator);
}

/// `TableModel::ClearCollator`: drops the collator of the process.
///
/// # Panics
///
/// Panics if no collator is set.
pub fn clear_collator() {
    let removed = {
        let mut slot = COLLATOR
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(slot.is_some(), "no collator is created");
        slot.take()
    };
    drop(removed);
}

/// `ui::TableModel`.
pub trait TableModel {
    /// Size of the table row icon, if used.
    const ICON_SIZE: i32 = 16;

    /// Number of rows in the model.
    fn row_count(&self) -> usize;

    /// The value at a particular location in the table.
    fn get_text(&self, row: usize, column_id: i32) -> Vec<u16>;

    /// The small icon that is displayed in the first column before the text.
    /// An empty image if there is no image.
    fn get_icon(&self, _row: usize) -> ImageModel {
        ImageModel::default()
    }

    /// The tooltip, if any, to show for a row.
    fn get_tooltip(&self, _row: usize) -> Vec<u16> {
        Vec::new()
    }

    /// The accessibility name and sort status of the header, from the titles
    /// and sort statuses of the visible columns.
    fn get_ax_name_for_header(
        &self,
        _visible_column_titles: &[Vec<u16>],
        _visible_column_sortable: &[Vec<u16>],
    ) -> Vec<u16> {
        Vec::new()
    }

    /// The accessibility name and sort status of one header cell. Returns the
    /// title by default.
    fn get_ax_name_for_header_cell(
        &self,
        visible_column_title: &[u16],
        _visible_column_sortable: &[u16],
    ) -> Vec<u16> {
        visible_column_title.to_vec()
    }

    /// The accessibility name of a row: the text of its first visible column.
    ///
    /// # Panics
    ///
    /// Panics if `row` is not less than [`Self::row_count`], or if
    /// `visible_column_ids` is empty.
    fn get_ax_name_for_row(&self, row: usize, visible_column_ids: &[i32]) -> Vec<u16> {
        assert!(row < self.row_count());
        let Some(&first_column_id) = visible_column_ids.first() else {
            panic!("no visible column");
        };
        self.get_text(row, first_column_id)
    }

    /// Sets the observer of the model. The model does not own it.
    fn set_observer(&mut self, observer: Option<std::rc::Weak<dyn TableModelObserver>>);

    /// Compares the values of the column `column_id` for two rows. Returns a
    /// value less than, equal to or greater than 0 as the first value is less
    /// than, equal to or greater than the second one. The comparison is
    /// locale specific and uses the collator of the process.
    ///
    /// # Panics
    ///
    /// Panics if a row is not less than [`Self::row_count`], or if no collator
    /// is set.
    fn compare_values(&self, row1: usize, row2: usize, column_id: i32) -> i32 {
        assert!(row1 < self.row_count());
        assert!(row2 < self.row_count());
        let collator = COLLATOR
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(collator) = collator else {
            panic!("no collator is created");
        };
        let value1 = self.get_text(row1, column_id);
        let value2 = self.get_text(row2, column_id);
        match collator.compare_string16(&value1, &value2) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }
}

/// `TableColumn::Alignment`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Alignment {
    /// Aligned to the left.
    #[default]
    Left,
    /// Aligned to the right.
    Right,
    /// Centered.
    Center,
}

/// `ui::TableColumn`: one column of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumn {
    /// The title of the column.
    pub title: Vec<u16>,
    /// A unique identifier of the column.
    pub id: i32,
    /// A fixed width in pixels if positive. If -1, the column takes a share
    /// of the width by `percent`, or is autosized if `percent` is 0.
    pub width: i32,
    /// The share of the available width, used when `width` is -1.
    pub percent: f32,
    /// Alignment of the content.
    pub alignment: Alignment,
    /// Whether the column is sortable. False by default.
    pub sortable: bool,
    /// The sort order that applies first. True by default.
    pub initial_sort_is_ascending: bool,
    /// How the text of the column is elided. `NoElide` by default.
    pub elide_behavior: ElideBehavior,
}

impl Default for TableColumn {
    /// The default constructor: id 0, width -1, no percent, left alignment, not
    /// sortable, and ascending first.
    fn default() -> Self {
        Self {
            title: Vec::new(),
            id: 0,
            width: -1,
            percent: 0.0,
            alignment: Alignment::Left,
            sortable: false,
            initial_sort_is_ascending: true,
            elide_behavior: ElideBehavior::NoElide,
        }
    }
}

impl TableColumn {
    /// `TableColumn(int id, Alignment alignment, int width, float percent)`:
    /// the title is the string resource `id`.
    pub fn with_resource_title(
        strings: &dyn ResourceStrings,
        id: i32,
        alignment: Alignment,
        width: i32,
        percent: f32,
    ) -> Self {
        Self {
            title: strings.get_string_utf16(id),
            id,
            width,
            percent,
            alignment,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rows {
        texts: Vec<Vec<u16>>,
    }

    impl TableModel for Rows {
        fn row_count(&self) -> usize {
            self.texts.len()
        }

        fn get_text(&self, row: usize, column_id: i32) -> Vec<u16> {
            let mut text = self.texts[row].clone();
            text.push(u16::try_from(column_id).unwrap_or(0));
            text
        }

        fn set_observer(&mut self, _observer: Option<std::rc::Weak<dyn TableModelObserver>>) {}
    }

    struct FakeStrings;

    impl ResourceStrings for FakeStrings {
        fn get_string_utf16(&self, id: i32) -> Vec<u16> {
            format!("title{id}").encode_utf16().collect()
        }
    }

    /// Compares strings by their UTF-16 code units, as a collator that has no
    /// locale rules would.
    struct CodeUnitCollator;

    impl Collator for CodeUnitCollator {
        fn compare_string16(&self, lhs: &[u16], rhs: &[u16]) -> Ordering {
            lhs.cmp(rhs)
        }
    }

    #[test]
    fn default_column() {
        let column = TableColumn::default();
        assert!(column.title.is_empty());
        assert_eq!(column.id, 0);
        assert_eq!(column.width, -1);
        assert_eq!(column.percent, 0.0);
        assert_eq!(column.alignment, Alignment::Left);
        assert!(!column.sortable);
        assert!(column.initial_sort_is_ascending);
        assert_eq!(column.elide_behavior, ElideBehavior::NoElide);
    }

    #[test]
    fn column_with_resource_title() {
        let column = TableColumn::with_resource_title(&FakeStrings, 7, Alignment::Right, 40, 0.5);
        assert_eq!(column.title, "title7".encode_utf16().collect::<Vec<u16>>());
        assert_eq!(column.id, 7);
        assert_eq!(column.width, 40);
        assert_eq!(column.percent, 0.5);
        assert_eq!(column.alignment, Alignment::Right);
        assert!(!column.sortable);
    }

    #[test]
    fn ax_name_for_row_is_the_first_visible_column() {
        let rows = Rows {
            texts: vec![vec![b'a'.into()], vec![b'b'.into()]],
        };
        assert_eq!(
            rows.get_ax_name_for_row(1, &[5, 6]),
            vec![u16::from(b'b'), 5]
        );
        assert_eq!(rows.get_ax_name_for_header_cell(&[1, 2], &[3]), vec![1, 2]);
        assert!(rows.get_ax_name_for_header(&[], &[]).is_empty());
        assert!(rows.get_tooltip(0).is_empty());
        assert!(rows.get_icon(0).is_empty());
        assert_eq!(Rows::ICON_SIZE, 16);
    }

    #[test]
    #[should_panic]
    fn ax_name_for_row_without_columns_panics() {
        let rows = Rows {
            texts: vec![vec![1]],
        };
        let _ = rows.get_ax_name_for_row(0, &[]);
    }

    #[test]
    fn compare_values_uses_the_collator_of_the_process() {
        let rows = Rows {
            texts: vec![vec![1], vec![2]],
        };
        create_collator(Arc::new(CodeUnitCollator));
        assert_eq!(rows.compare_values(0, 1, 0), -1);
        assert_eq!(rows.compare_values(1, 0, 0), 1);
        assert_eq!(rows.compare_values(1, 1, 0), 0);
        clear_collator();
    }
}
