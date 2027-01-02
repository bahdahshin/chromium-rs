// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/profiles/profile_statistics_common.{h,cc}`.

use std::rc::Rc;

/// `profiles::kProfileStatisticsBrowsingHistory`.
pub const PROFILE_STATISTICS_BROWSING_HISTORY: &str = "BrowsingHistory";
/// `profiles::kProfileStatisticsPasswords`.
pub const PROFILE_STATISTICS_PASSWORDS: &str = "Passwords";
/// `profiles::kProfileStatisticsBookmarks`.
pub const PROFILE_STATISTICS_BOOKMARKS: &str = "Bookmarks";
/// `profiles::kProfileStatisticsAutofill`.
pub const PROFILE_STATISTICS_AUTOFILL: &str = "Autofill";
/// `profiles::kProfileStatisticsCategories`, in the same order.
pub const PROFILE_STATISTICS_CATEGORIES: [&str; 4] = [
    PROFILE_STATISTICS_BROWSING_HISTORY,
    PROFILE_STATISTICS_PASSWORDS,
    PROFILE_STATISTICS_BOOKMARKS,
    PROFILE_STATISTICS_AUTOFILL,
];

/// `profiles::ProfileCategoryStat`: the count of one category.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileCategoryStat {
    pub category: String,
    pub count: i32,
}

/// `profiles::ProfileCategoryStats`.
pub type ProfileCategoryStats = Vec<ProfileCategoryStat>;

/// `profiles::ProfileStatisticsCallback`: `base::RepeatingCallback`.
pub type ProfileStatisticsCallback = Rc<dyn Fn(ProfileCategoryStats)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_in_order() {
        assert_eq!(
            PROFILE_STATISTICS_CATEGORIES,
            ["BrowsingHistory", "Passwords", "Bookmarks", "Autofill"]
        );
    }
}
