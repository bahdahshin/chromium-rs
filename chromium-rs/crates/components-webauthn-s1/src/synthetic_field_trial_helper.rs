// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/saved_tab_groups/public/synthetic_field_trial_helper.{h,cc}`.

/// `tab_groups::kSyncedTabGroupFieldTrialName`.
pub const SYNCED_TAB_GROUP_FIELD_TRIAL_NAME: &str = "TabGroup_SyncedTabGroup";
/// `tab_groups::kSharedTabGroupFieldTrialName`.
pub const SHARED_TAB_GROUP_FIELD_TRIAL_NAME: &str = "TabGroup_SharedTabGroup";
/// `tab_groups::kHasOwnedTabGroupTypeName`.
pub const HAS_OWNED_TAB_GROUP_TYPE_NAME: &str = "Owned";
/// `tab_groups::kHasNotOwnedTabGroupTypeName`.
pub const HAS_NOT_OWNED_TAB_GROUP_TYPE_NAME: &str = "Unowned";

/// `tab_groups::SyntheticFieldTrialHelper`. Each flag is set once to true, and
/// its callback runs when the flag changes.
pub struct SyntheticFieldTrialHelper {
    /// Whether the service had a saved group during the browser session. It
    /// does not change once it is true.
    had_saved_tab_group: Option<bool>,
    /// Whether the service had a shared group during the browser session. It
    /// does not change once it is true.
    had_shared_tab_group: Option<bool>,
    on_had_saved_tab_group_changed_callback: Box<dyn FnMut(bool)>,
    on_had_shared_tab_group_changed_callback: Box<dyn FnMut(bool)>,
}

impl SyntheticFieldTrialHelper {
    /// Makes a helper with the callbacks that run when a flag changes.
    pub fn new(
        on_had_saved_tab_group_changed_callback: Box<dyn FnMut(bool)>,
        on_had_shared_tab_group_changed_callback: Box<dyn FnMut(bool)>,
    ) -> Self {
        Self {
            had_saved_tab_group: None,
            had_shared_tab_group: None,
            on_had_saved_tab_group_changed_callback,
            on_had_shared_tab_group_changed_callback,
        }
    }

    /// Updates `had_saved_tab_group` if it is unset or not true yet.
    pub fn update_had_saved_tab_group_if_needed(&mut self, had_saved_tab_group: bool) {
        if let Some(previous) = self.had_saved_tab_group {
            if previous || !had_saved_tab_group {
                return;
            }
        }
        self.had_saved_tab_group = Some(had_saved_tab_group);
        (self.on_had_saved_tab_group_changed_callback)(had_saved_tab_group);
    }

    /// Updates `had_shared_tab_group` if it is unset or not true yet.
    pub fn update_had_shared_tab_group_if_needed(&mut self, had_shared_tab_group: bool) {
        if let Some(previous) = self.had_shared_tab_group {
            if previous || !had_shared_tab_group {
                return;
            }
        }
        self.had_shared_tab_group = Some(had_shared_tab_group);
        (self.on_had_shared_tab_group_changed_callback)(had_shared_tab_group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Fixture {
        helper: SyntheticFieldTrialHelper,
        saved_count: Rc<Cell<i32>>,
        shared_count: Rc<Cell<i32>>,
        had_saved: Rc<Cell<bool>>,
        had_shared: Rc<Cell<bool>>,
    }

    fn fixture() -> Fixture {
        let saved_count = Rc::new(Cell::new(0));
        let shared_count = Rc::new(Cell::new(0));
        let had_saved = Rc::new(Cell::new(false));
        let had_shared = Rc::new(Cell::new(false));
        let helper = {
            let (count, value) = (Rc::clone(&saved_count), Rc::clone(&had_saved));
            let saved_callback = Box::new(move |had: bool| {
                count.set(count.get() + 1);
                value.set(had);
            });
            let (count, value) = (Rc::clone(&shared_count), Rc::clone(&had_shared));
            let shared_callback = Box::new(move |had: bool| {
                count.set(count.get() + 1);
                value.set(had);
            });
            SyntheticFieldTrialHelper::new(saved_callback, shared_callback)
        };
        Fixture {
            helper,
            saved_count,
            shared_count,
            had_saved,
            had_shared,
        }
    }

    #[test]
    fn update_had_saved_tab_group_if_needed() {
        let mut f = fixture();
        f.helper.update_had_saved_tab_group_if_needed(false);
        assert!(!f.had_saved.get());
        assert_eq!(f.saved_count.get(), 1);
        f.helper.update_had_saved_tab_group_if_needed(false);
        assert!(!f.had_saved.get());
        assert_eq!(f.saved_count.get(), 1);
        f.helper.update_had_saved_tab_group_if_needed(true);
        assert!(f.had_saved.get());
        assert_eq!(f.saved_count.get(), 2);
        f.helper.update_had_saved_tab_group_if_needed(false);
        assert!(f.had_saved.get());
        assert_eq!(f.saved_count.get(), 2);
        f.helper.update_had_saved_tab_group_if_needed(true);
        assert!(f.had_saved.get());
        assert_eq!(f.saved_count.get(), 2);
    }

    #[test]
    fn update_had_shared_tab_group_if_needed() {
        let mut f = fixture();
        f.helper.update_had_shared_tab_group_if_needed(false);
        assert!(!f.had_shared.get());
        assert_eq!(f.shared_count.get(), 1);
        f.helper.update_had_shared_tab_group_if_needed(false);
        assert!(!f.had_shared.get());
        assert_eq!(f.shared_count.get(), 1);
        f.helper.update_had_shared_tab_group_if_needed(true);
        assert!(f.had_shared.get());
        assert_eq!(f.shared_count.get(), 2);
        f.helper.update_had_shared_tab_group_if_needed(false);
        assert!(f.had_shared.get());
        assert_eq!(f.shared_count.get(), 2);
        f.helper.update_had_shared_tab_group_if_needed(true);
        assert!(f.had_shared.get());
        assert_eq!(f.shared_count.get(), 2);
    }

    #[test]
    fn names_of_the_field_trials() {
        assert_eq!(SYNCED_TAB_GROUP_FIELD_TRIAL_NAME, "TabGroup_SyncedTabGroup");
        assert_eq!(SHARED_TAB_GROUP_FIELD_TRIAL_NAME, "TabGroup_SharedTabGroup");
        assert_eq!(HAS_OWNED_TAB_GROUP_TYPE_NAME, "Owned");
        assert_eq!(HAS_NOT_OWNED_TAB_GROUP_TYPE_NAME, "Unowned");
    }
}
