// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers that shorten a referrer chain for the navigation observer.
//!
//! Port of
//! `components/safe_browsing/content/browser/navigation_observer/safe_browsing_navigation_observer_manager_util.{h,cc}`.

use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ReferrerChainEntry, ReferrerChainEntry_NavigationInitiation,
};

use crate::referrer_chain_provider::ReferrerChain;

/// Replaces non user gesture entries with empty entries when the referrer chain
/// is longer than `max_allowed_length`.
pub fn maybe_remove_non_user_gesture_referrer_entries(
    referrer_chain: &mut ReferrerChain,
    max_allowed_length: i32,
) {
    // The length and the limit are both `int`, so the difference is computed
    // in `int`.
    let extra_entries = (referrer_chain.len() as i32).wrapping_sub(max_allowed_length);
    if extra_entries > 0 {
        remove_non_user_gesture_referrer_entries(referrer_chain, max_allowed_length);
    }
}

/// Replaces non user gesture entries with empty entries until the chain has
/// at most `max_allowed_length` entries.
///
/// Middle entries, whose neighbours are both non user gesture entries, are
/// emptied first. Other non user gesture entries are emptied only when the
/// middle entries are not enough.
pub fn remove_non_user_gesture_referrer_entries(
    referrer_chain_entries: &mut ReferrerChain,
    max_allowed_length: i32,
) {
    let user_gesture_indices = get_user_gesture_navigation_entries_indices(referrer_chain_entries);

    // "Middle indices" means the entries adjacent to this entry are both non user
    // gesture. "Non middle indices" means there is at least one adjacent entry
    // that is non user gesture. The first and the last entries are non middle.
    let mut middle_indices: Vec<i32> = Vec::new();
    let mut non_middle_indices: Vec<i32> = Vec::new();
    let mut user_gesture_index: usize = 0;
    for (entry_index, entry) in referrer_chain_entries.iter().enumerate() {
        if !is_renderer_initiated_without_user_gesture(entry) {
            continue;
        }
        // Past the last user gesture index there is no current value, so no
        // entry counts as next to one.
        let current = user_gesture_indices
            .get(user_gesture_index)
            .and_then(|&index| usize::try_from(index).ok());
        let is_next_to_user_gesture = current.is_some_and(|current| {
            entry_index == current
                || entry_index == current + 1
                || current.checked_sub(1) == Some(entry_index)
        });
        if is_next_to_user_gesture {
            non_middle_indices.push(entry_index as i32);
            // If the current index is right after a user gesture index, move the
            // user gesture index to the next index in `user_gesture_indices`.
            if current.is_some_and(|current| entry_index == current + 1) {
                user_gesture_index += 1;
            }
        } else {
            middle_indices.push(entry_index as i32);
        }
    }

    // The count is computed in `int` and then stored as an unsigned value.
    let difference = (referrer_chain_entries.len() as i32).wrapping_sub(max_allowed_length);
    let mut extra_entries = difference as isize as usize;
    let middle_omit_entries = middle_indices.len().min(extra_entries);
    extra_entries -= middle_omit_entries;
    let non_middle_omit_entries = non_middle_indices.len().min(extra_entries);

    remove_extra_indices_in_referrer_chain(
        referrer_chain_entries,
        middle_indices,
        middle_omit_entries as i32,
    );
    remove_extra_indices_in_referrer_chain(
        referrer_chain_entries,
        non_middle_indices,
        non_middle_omit_entries as i32,
    );
}

/// Returns the indices of all user gesture navigation entries in
/// `referrer_chain`. Client redirects are also counted as non user gesture
/// entries.
pub fn get_user_gesture_navigation_entries_indices(referrer_chain: &ReferrerChain) -> Vec<i32> {
    referrer_chain
        .iter()
        .enumerate()
        .filter(|(_, entry)| !is_renderer_initiated_without_user_gesture(entry))
        .map(|(index, _)| index as i32)
        .collect()
}

/// Replaces up to `extra_entries` of the entries listed in `indices_to_remove`
/// with empty entries.
///
/// The entries that are removed are taken from the middle of `indices_to_remove`,
/// so the first and the last listed entries are kept when the count is
/// smaller than the length of the list. A negative count removes nothing. A
/// count larger than the list removes every listed entry.
pub fn remove_extra_indices_in_referrer_chain(
    referrer_chain_entries: &mut ReferrerChain,
    indices_to_remove: Vec<i32>,
    extra_entries: i32,
) {
    if extra_entries <= 0 || indices_to_remove.is_empty() {
        return;
    }
    let count = indices_to_remove.len();
    let extra = extra_entries as usize;
    // The window of positions in `indices_to_remove` starts in the middle of
    // the list, and is clamped to the list.
    let mut beginning_index = (count / 2).saturating_sub(extra / 2);
    let end_index = beginning_index.saturating_add(extra - 1).min(count - 1);

    let old_entries = std::mem::take(referrer_chain_entries);
    let mut entries_copy: ReferrerChain = Vec::with_capacity(old_entries.len());
    // Keeps the last index that was read from the window, as the C++ does.
    let mut removal_index: Option<i32> = None;
    for (index, entry) in old_entries.into_iter().enumerate() {
        if beginning_index <= end_index {
            removal_index = indices_to_remove.get(beginning_index).copied();
        }
        if removal_index == Some(index as i32) {
            // Replace with an empty entry.
            entries_copy.push(ReferrerChainEntry::default());
            beginning_index += 1;
        } else {
            entries_copy.push(entry);
        }
    }
    *referrer_chain_entries = entries_copy;
}

fn is_renderer_initiated_without_user_gesture(entry: &ReferrerChainEntry) -> bool {
    entry.navigation_initiation()
        == ReferrerChainEntry_NavigationInitiation::RENDERER_INITIATED_WITHOUT_USER_GESTURE
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::safe_browsing::core::common::proto::csd::ReferrerChainEntry_URLType;

    fn entry(
        initiation: ReferrerChainEntry_NavigationInitiation,
        url_type: ReferrerChainEntry_URLType,
        url: &str,
    ) -> ReferrerChainEntry {
        ReferrerChainEntry {
            navigation_initiation: Some(initiation),
            r#type: Some(url_type),
            url: Some(url.to_string()),
            ..Default::default()
        }
    }

    fn browser_entry(url_type: ReferrerChainEntry_URLType, url: &str) -> ReferrerChainEntry {
        entry(
            ReferrerChainEntry_NavigationInitiation::BROWSER_INITIATED,
            url_type,
            url,
        )
    }

    fn redirect_entry(url: &str) -> ReferrerChainEntry {
        entry(
            ReferrerChainEntry_NavigationInitiation::RENDERER_INITIATED_WITHOUT_USER_GESTURE,
            ReferrerChainEntry_URLType::CLIENT_REDIRECT,
            url,
        )
    }

    // Before:
    // Gesture(0) -> Gesture(1) -> NonGesture(2..11) -> Gesture(12)
    // After:
    // Gesture(0) -> Gesture(1) -> NonGesture(2..5) -> Empty(6..8) ->
    // NonGesture(9..11) -> Gesture(12)
    #[test]
    fn remove_middle_non_user_gesture_entries() {
        let mut referrer_chain: ReferrerChain = Vec::new();
        // One landing page, one landing referrer, 10 client redirects, and
        // lastly one more landing page.
        referrer_chain.push(browser_entry(
            ReferrerChainEntry_URLType::LANDING_PAGE,
            "http://landing_page.com",
        ));
        referrer_chain.push(browser_entry(
            ReferrerChainEntry_URLType::LANDING_REFERRER,
            "http://landing_referrer.com",
        ));
        for i in 0..10 {
            referrer_chain.push(redirect_entry(&format!("http://client_redirect.com{i}")));
        }
        referrer_chain.push(browser_entry(
            ReferrerChainEntry_URLType::LANDING_REFERRER,
            "http://landing_page.com",
        ));

        assert_eq!(
            vec![0, 1, 12],
            get_user_gesture_navigation_entries_indices(&referrer_chain)
        );

        remove_non_user_gesture_referrer_entries(&mut referrer_chain, 10);

        assert_eq!("http://landing_page.com", referrer_chain[0].url());
        assert_eq!("http://landing_referrer.com", referrer_chain[1].url());
        for (counter, entry) in referrer_chain.iter().skip(2).take(10).enumerate() {
            let index = counter + 2;
            // The middle entries should have an empty ReferrerChainEntry.
            if index == 6 || index == 7 || index == 8 {
                assert_eq!("", entry.url());
            } else {
                assert_eq!(format!("http://client_redirect.com{counter}"), entry.url());
            }
        }
        assert_eq!("http://landing_page.com", referrer_chain[12].url());
    }

    #[test]
    fn do_not_remove_middle_non_user_gesture_entries_if_length_is_less_than_max_allowed() {
        let mut referrer_chain: ReferrerChain = Vec::new();
        for index in 0..13 {
            if index == 0 || index == 1 || index == 12 {
                referrer_chain.push(browser_entry(
                    ReferrerChainEntry_URLType::LANDING_REFERRER,
                    "http://landing_referrer.com",
                ));
            } else {
                referrer_chain.push(redirect_entry(&format!(
                    "http://client_redirect.com{index}"
                )));
            }
        }

        assert_eq!(
            vec![0, 1, 12],
            get_user_gesture_navigation_entries_indices(&referrer_chain)
        );

        remove_non_user_gesture_referrer_entries(&mut referrer_chain, 13);
        // Nothing should be removed because the max length is 13.
        for (index, entry) in referrer_chain.iter().enumerate().take(13) {
            if index == 0 || index == 1 || index == 12 {
                assert_eq!("http://landing_referrer.com", entry.url());
            } else {
                assert_eq!(format!("http://client_redirect.com{index}"), entry.url());
            }
        }
    }

    // Before:
    // Gesture(0) -> NonGesture(1...4) -> Gesture(5) -> NonGesture(6...9) ->
    // Gesture(10) -> NonGesture(11...12)
    // After:
    // Gesture(0) -> NonGesture(1...2) -> Empty(3) -> NonGesture(4) ->
    // Gesture(5) -> NonGesture(6) -> Empty(7...8) -> NonGesture(9) ->
    // Gesture(10) -> NonGesture(11...12)
    #[test]
    fn remove_non_consecutive_middle_non_user_gesture_entries() {
        let mut referrer_chain: ReferrerChain = Vec::new();
        // Entries alternate between one user gesture entry and four non user
        // gesture entries.
        for index in 0..13 {
            if index == 0 || index == 5 || index == 10 {
                referrer_chain.push(browser_entry(
                    ReferrerChainEntry_URLType::LANDING_PAGE,
                    "http://landing_page.com",
                ));
            } else {
                referrer_chain.push(redirect_entry(&format!(
                    "http://client_redirect.com{index}"
                )));
            }
        }

        assert_eq!(
            vec![0, 5, 10],
            get_user_gesture_navigation_entries_indices(&referrer_chain)
        );

        remove_non_user_gesture_referrer_entries(&mut referrer_chain, 10);

        for (index, entry) in referrer_chain.iter().enumerate().take(13) {
            // Checks the entry at `index`, where the C++ test checks entry 0.
            // The expected values are the same.
            if index == 0 || index == 5 || index == 10 {
                assert_eq!("http://landing_page.com", entry.url());
            } else if index == 3 || index == 7 || index == 8 {
                assert_eq!("", entry.url());
            } else {
                assert_eq!(format!("http://client_redirect.com{index}"), entry.url());
            }
        }
    }

    // Before:
    // Gesture(0) -> NonGesture(1) -> Gesture(2) -> NG(3) -> G(4) -> NG(5) -> G(6)
    // -> NG(7) -> G(8)
    // After:
    // Gesture(0) -> NonGesture(1) -> Gesture(2) -> E(3) -> G(4) -> E(5) -> G(6) ->
    // E(7) -> G(8)
    #[test]
    fn remove_non_middle_non_user_gesture_entries() {
        let mut referrer_chain: ReferrerChain = Vec::new();
        // Alternating user gesture and non user gesture entries.
        for index in 0..8 {
            if index % 2 == 0 {
                referrer_chain.push(browser_entry(
                    ReferrerChainEntry_URLType::LANDING_PAGE,
                    "http://landing_page.com",
                ));
            } else {
                referrer_chain.push(redirect_entry("http://client_redirect.com"));
            }
        }

        assert_eq!(
            vec![0, 2, 4, 6],
            get_user_gesture_navigation_entries_indices(&referrer_chain)
        );

        remove_non_user_gesture_referrer_entries(&mut referrer_chain, 5);

        for (index, entry) in referrer_chain.iter().enumerate().take(8) {
            if index % 2 == 0 {
                assert_eq!("http://landing_page.com", entry.url());
            } else if index == 3 || index == 5 || index == 7 {
                assert_eq!("", entry.url());
            } else {
                assert_eq!("http://client_redirect.com", entry.url());
            }
        }
    }

    // Before:
    // NonGesture(0) -> Gesture(1) -> NonGesture(2) -> G(3) -> NG(4) -> G(5) ->
    // NG(6) -> G(7) -> NG(8)
    // After:
    // NonGesture(0) -> Gesture(1) -> E(2) -> G(3) -> E(4) -> G(5) -> E(6) ->
    // G(7) -> NG(8)
    #[test]
    fn remove_non_middle_non_user_gesture_entries_with_client_redirect_start() {
        let mut referrer_chain: ReferrerChain = Vec::new();
        // Alternating non user gesture and user gesture entries.
        for index in 0..8 {
            if index % 2 == 0 {
                referrer_chain.push(redirect_entry("http://client_redirect.com"));
            } else {
                referrer_chain.push(browser_entry(
                    ReferrerChainEntry_URLType::LANDING_PAGE,
                    "http://landing_page.com",
                ));
            }
        }

        assert_eq!(
            vec![1, 3, 5, 7],
            get_user_gesture_navigation_entries_indices(&referrer_chain)
        );

        remove_non_user_gesture_referrer_entries(&mut referrer_chain, 5);

        for (index, entry) in referrer_chain.iter().enumerate().take(8) {
            if index == 2 || index == 4 || index == 6 {
                assert_eq!("", entry.url());
            } else if index % 2 == 0 {
                assert_eq!("http://client_redirect.com", entry.url());
            } else {
                assert_eq!("http://landing_page.com", entry.url());
            }
        }
    }
}
