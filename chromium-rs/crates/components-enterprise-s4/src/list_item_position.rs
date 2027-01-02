// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/blocked_content/list_item_position.h` and `.cc`.

/// `blocked_content::ListItemPosition`. The values are stored in histograms,
/// so they keep the C++ numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ListItemPosition {
    OnlyItem = 0,
    FirstItem = 1,
    MiddleItem = 2,
    LastItem = 3,
}

impl ListItemPosition {
    /// `kMaxValue`: the largest value, `kLastItem`.
    pub const MAX_VALUE: Self = Self::LastItem;
}

/// `GetListItemPositionFromDistance`.
///
/// # Panics
///
/// In debug builds only, panics if `total_size` is zero (`DCHECK(total_size)`),
/// or if there is one item and `distance` is not zero (`DCHECK_EQ(0u, distance)`).
pub fn get_list_item_position_from_distance(
    distance: usize,
    total_size: usize,
) -> ListItemPosition {
    debug_assert!(total_size != 0);
    if total_size == 1 {
        debug_assert_eq!(0, distance);
        return ListItemPosition::OnlyItem;
    }
    if distance == 0 {
        return ListItemPosition::FirstItem;
    }
    if distance == total_size - 1 {
        return ListItemPosition::LastItem;
    }
    ListItemPosition::MiddleItem
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_item() {
        assert_eq!(
            get_list_item_position_from_distance(0, 1),
            ListItemPosition::OnlyItem
        );
    }

    #[test]
    fn first_middle_last() {
        assert_eq!(
            get_list_item_position_from_distance(0, 3),
            ListItemPosition::FirstItem
        );
        assert_eq!(
            get_list_item_position_from_distance(1, 3),
            ListItemPosition::MiddleItem
        );
        assert_eq!(
            get_list_item_position_from_distance(2, 3),
            ListItemPosition::LastItem
        );
    }

    #[test]
    fn max_value_is_last_item() {
        assert_eq!(ListItemPosition::MAX_VALUE as i32, 3);
    }
}
