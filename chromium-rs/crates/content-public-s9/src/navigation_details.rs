// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/navigation_details.{h,cc}`.

use url_s2::gurl::GURL;

/// `content::LoadCommittedDetails`. `E` is the navigation entry type; the C++
/// `raw_ptr<NavigationEntry>` becomes a borrowed reference, or `None`.
pub struct LoadCommittedDetails<'a, E: ?Sized> {
    /// The committed entry. This is the active entry in the controller.
    pub entry: Option<&'a E>,
    /// The index of the previously committed entry, or -1 if there is none.
    pub previous_entry_index: i32,
    /// The previous main frame URL. It may be empty if there was no last
    /// committed entry.
    pub previous_main_frame_url: GURL,
    /// Whether the committed entry has replaced the existing one.
    pub did_replace_entry: bool,
    /// Whether the navigation happened without changing document.
    pub is_same_document: bool,
    /// Whether the main frame was navigated. False means a sub-frame.
    pub is_main_frame: bool,
    /// Whether the navigation is in the primary page.
    pub is_in_active_page: bool,
    /// Whether the navigation triggered a prerender activation.
    pub is_prerender_activation: bool,
    /// The HTTP status code for this entry.
    pub http_status_code: i32,
    /// Whether the entry that is about to be created or updated should still
    /// be marked as the initial NavigationEntry.
    pub should_stay_as_initial_entry: bool,
}

impl<E: ?Sized> LoadCommittedDetails<'_, E> {
    /// `is_navigation_to_different_page()`: whether the main frame navigated to
    /// a different page, not scrolling to a fragment of the current page.
    pub fn is_navigation_to_different_page(&self) -> bool {
        self.is_main_frame && !self.is_same_document
    }
}

impl<E: ?Sized> Default for LoadCommittedDetails<'_, E> {
    /// By default the entry is filled according to a new main frame navigation.
    fn default() -> Self {
        Self {
            entry: None,
            previous_entry_index: -1,
            previous_main_frame_url: GURL::default(),
            did_replace_entry: false,
            is_same_document: false,
            is_main_frame: true,
            is_in_active_page: false,
            is_prerender_activation: false,
            http_status_code: 0,
            should_stay_as_initial_entry: false,
        }
    }
}

impl<E: ?Sized> Clone for LoadCommittedDetails<'_, E> {
    fn clone(&self) -> Self {
        Self {
            entry: self.entry,
            previous_entry_index: self.previous_entry_index,
            previous_main_frame_url: self.previous_main_frame_url.clone(),
            did_replace_entry: self.did_replace_entry,
            is_same_document: self.is_same_document,
            is_main_frame: self.is_main_frame,
            is_in_active_page: self.is_in_active_page,
            is_prerender_activation: self.is_prerender_activation,
            http_status_code: self.http_status_code,
            should_stay_as_initial_entry: self.should_stay_as_initial_entry,
        }
    }
}

/// `content::EntryChangedDetails`.
pub struct EntryChangedDetails<'a, E: ?Sized> {
    /// The changed navigation entry after it has been updated.
    pub changed_entry: &'a E,
    /// The current index in the back/forward list of the entry.
    pub index: i32,
}

impl<E: ?Sized> Clone for EntryChangedDetails<'_, E> {
    fn clone(&self) -> Self {
        Self {
            changed_entry: self.changed_entry,
            index: self.index,
        }
    }
}

/// `content::PrunedDetails`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrunedDetails {
    /// The index starting at which `count` entries were removed.
    pub index: i32,
    /// The number of entries removed.
    pub count: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_a_new_main_frame_navigation() {
        let details = LoadCommittedDetails::<u8>::default();
        assert!(details.entry.is_none());
        assert_eq!(details.previous_entry_index, -1);
        assert!(details.previous_main_frame_url.is_empty());
        assert!(details.is_main_frame);
        assert!(!details.is_same_document);
        assert_eq!(details.http_status_code, 0);
        assert!(details.is_navigation_to_different_page());
    }

    #[test]
    fn same_document_is_not_a_different_page() {
        let details = LoadCommittedDetails::<u8> {
            is_same_document: true,
            ..Default::default()
        };
        assert!(!details.is_navigation_to_different_page());
    }

    #[test]
    fn subframe_is_not_a_different_page() {
        let details = LoadCommittedDetails::<u8> {
            is_main_frame: false,
            ..Default::default()
        };
        assert!(!details.is_navigation_to_different_page());
    }

    #[test]
    fn clone_keeps_the_entry_reference() {
        let entry = 5_u8;
        let details = LoadCommittedDetails {
            entry: Some(&entry),
            ..LoadCommittedDetails::<u8>::default()
        };
        let copy = details.clone();
        assert!(copy.entry.is_some_and(|e| std::ptr::eq(e, &entry)));
    }

    #[test]
    fn entry_changed_details_keeps_the_index() {
        let entry = 9_u8;
        let details = EntryChangedDetails {
            changed_entry: &entry,
            index: 3,
        };
        let copy = details.clone();
        assert_eq!(copy.index, 3);
        assert!(std::ptr::eq(copy.changed_entry, &entry));
    }

    #[test]
    fn pruned_details_compare_by_value() {
        let a = PrunedDetails { index: 1, count: 2 };
        assert_eq!(a, PrunedDetails { index: 1, count: 2 });
        assert_ne!(a, PrunedDetails { index: 0, count: 2 });
    }
}
