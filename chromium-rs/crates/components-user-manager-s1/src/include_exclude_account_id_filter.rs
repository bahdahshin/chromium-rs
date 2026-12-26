// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/user_manager/include_exclude_account_id_filter.h` and `.cc`: a
//! filter that tells whether an account id is in a set, from an include list,
//! an exclude list and a default.

use std::collections::BTreeMap;

use crate::account_id::AccountId;

/// The account ids of a set. Like `base::flat_set<AccountId>` with
/// `operator<`, two account ids are the same member when their emails are the
/// same. The first one given is kept.
#[derive(Clone, Debug, Default)]
struct AccountIdSet {
    members: BTreeMap<String, AccountId>,
}

impl AccountIdSet {
    fn from_list(list: Vec<AccountId>) -> AccountIdSet {
        let mut members = BTreeMap::new();
        for item in list {
            members
                .entry(item.get_user_email().to_string())
                .or_insert(item);
        }
        AccountIdSet { members }
    }

    /// `set.count(item) > 0`.
    fn contains(&self, item: &AccountId) -> bool {
        self.members.contains_key(item.get_user_email())
    }

    /// `AreSetsMutuallyExclusive`: true if no item of `self` is in `other`.
    fn is_mutually_exclusive_with(&self, other: &AccountIdSet) -> bool {
        self.members
            .keys()
            .all(|email| !other.members.contains_key(email))
    }
}

/// `IncludeExcludeAccountIdFilter`: tells whether an account id is included.
///
/// It holds an include set, an exclude set, and a flag that says whether an
/// item is included when it is in neither set.
#[derive(Clone, Debug, Default)]
pub struct IncludeExcludeAccountIdFilter {
    included_by_default: bool,
    include_set: AccountIdSet,
    exclude_set: AccountIdSet,
}

impl IncludeExcludeAccountIdFilter {
    /// The default constructor: nothing is included by default and both sets
    /// are empty.
    pub fn new() -> IncludeExcludeAccountIdFilter {
        IncludeExcludeAccountIdFilter::default()
    }

    /// The constructor with the lists. The C++ `DCHECK`s that the two sets do
    /// not overlap; that check is a `debug_assert!` here, and the lists are
    /// kept in any case.
    pub fn with_lists(
        included_by_default: bool,
        include_list: Vec<AccountId>,
        exclude_list: Vec<AccountId>,
    ) -> IncludeExcludeAccountIdFilter {
        let include_set = AccountIdSet::from_list(include_list);
        let exclude_set = AccountIdSet::from_list(exclude_list);
        debug_assert!(include_set.is_mutually_exclusive_with(&exclude_set));
        IncludeExcludeAccountIdFilter {
            included_by_default,
            include_set,
            exclude_set,
        }
    }

    /// `IsAccountIdIncluded`: true if `item` is in the include set, false if it
    /// is in the exclude set, and otherwise the default.
    pub fn is_account_id_included(&self, item: &AccountId) -> bool {
        if self.include_set.contains(item) {
            return true;
        }
        if self.exclude_set.contains(item) {
            return false;
        }
        self.included_by_default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INCLUDED_ITEM1: &str = "included_item1";
    const INCLUDED_ITEM2: &str = "included_item2";
    const EXCLUDED_ITEM1: &str = "excluded_item1";
    const EXCLUDED_ITEM2: &str = "excluded_item2";
    const NON_LISTED_ITEM: &str = "non_listed_item";

    fn create_filter(included_by_default: bool) -> IncludeExcludeAccountIdFilter {
        IncludeExcludeAccountIdFilter::with_lists(
            included_by_default,
            vec![
                AccountId::from_user_email(INCLUDED_ITEM1),
                AccountId::from_user_email(INCLUDED_ITEM2),
            ],
            vec![
                AccountId::from_user_email(EXCLUDED_ITEM1),
                AccountId::from_user_email(EXCLUDED_ITEM2),
            ],
        )
    }

    #[test]
    fn default_constructor() {
        let filter = IncludeExcludeAccountIdFilter::new();
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(NON_LISTED_ITEM)));
    }

    #[test]
    fn included_by_default() {
        let filter = create_filter(true);
        assert!(filter.is_account_id_included(&AccountId::from_user_email(NON_LISTED_ITEM)));
        assert!(filter.is_account_id_included(&AccountId::from_user_email(INCLUDED_ITEM1)));
        assert!(filter.is_account_id_included(&AccountId::from_user_email(INCLUDED_ITEM2)));
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(EXCLUDED_ITEM1)));
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(EXCLUDED_ITEM2)));
    }

    #[test]
    fn excluded_by_default() {
        let filter = create_filter(false);
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(NON_LISTED_ITEM)));
        assert!(filter.is_account_id_included(&AccountId::from_user_email(INCLUDED_ITEM1)));
        assert!(filter.is_account_id_included(&AccountId::from_user_email(INCLUDED_ITEM2)));
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(EXCLUDED_ITEM1)));
        assert!(!filter.is_account_id_included(&AccountId::from_user_email(EXCLUDED_ITEM2)));
    }

    #[test]
    fn include_wins_over_default_and_duplicates_are_kept_once() {
        let filter = IncludeExcludeAccountIdFilter::with_lists(
            false,
            vec![
                AccountId::from_user_email(INCLUDED_ITEM1),
                AccountId::from_user_email(INCLUDED_ITEM1),
            ],
            vec![],
        );
        assert!(filter.is_account_id_included(&AccountId::from_user_email(INCLUDED_ITEM1)));
        assert_eq!(filter.include_set.members.len(), 1);
    }
}
