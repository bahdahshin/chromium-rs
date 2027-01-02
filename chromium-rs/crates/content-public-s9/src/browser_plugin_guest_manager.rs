// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_plugin_guest_manager.{h,cc}`.
//!
//! The C++ class has no state. Its `WebContents`, `Page` and guest page
//! types are associated types, because the concrete classes are in other
//! slices.

/// `content::BrowserPluginGuestManager`. The default bodies are the C++ ones.
pub trait BrowserPluginGuestManager {
    /// The `WebContents` type of the embedder and of its guests.
    type WebContents: ?Sized;
    /// The `Page` type of an owner page.
    type Page: ?Sized;
    /// The `GuestPageHolder` type of a guest page.
    type GuestPageHolder: ?Sized;

    /// Calls `f` for each guest `WebContents` of `owner_web_contents` that
    /// has not been attached yet.
    fn for_each_unattached_guest_contents(
        &self,
        _owner_web_contents: &Self::WebContents,
        _f: &mut dyn FnMut(&Self::WebContents),
    ) {
    }

    /// Calls `f` for each guest page of `owner_page` that has not been attached
    /// yet.
    fn for_each_unattached_guest_page(
        &self,
        _owner_page: &mut Self::Page,
        _f: &mut dyn FnMut(&mut Self::GuestPageHolder),
    ) {
    }

    /// Calls `f` for each guest of `owner_web_contents`. If `f` returns true,
    /// the iteration stops early. Returns whether it stopped early. The default
    /// returns false.
    fn for_each_guest(
        &self,
        _owner_web_contents: &Self::WebContents,
        _f: &mut dyn FnMut(&Self::WebContents) -> bool,
    ) -> bool {
        false
    }

    /// Returns the full-page guest of `embedder_web_contents`, if there is one.
    /// The default returns none.
    fn get_full_page_guest<'a>(
        &'a self,
        _embedder_web_contents: &Self::WebContents,
    ) -> Option<&'a Self::WebContents> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Guests;

    impl BrowserPluginGuestManager for Guests {
        type WebContents = u32;
        type Page = u32;
        type GuestPageHolder = u32;
    }

    #[test]
    fn for_each_guest_visits_nothing_by_default() {
        let mut visited = 0;
        let stopped = Guests.for_each_guest(&1, &mut |_| {
            visited += 1;
            true
        });
        assert!(!stopped);
        assert_eq!(visited, 0);
    }

    #[test]
    fn unattached_guests_are_not_visited_by_default() {
        let mut visited = 0;
        Guests.for_each_unattached_guest_contents(&1, &mut |_| visited += 1);
        Guests.for_each_unattached_guest_page(&mut 1, &mut |_| visited += 1);
        assert_eq!(visited, 0);
    }

    #[test]
    fn there_is_no_full_page_guest_by_default() {
        assert!(Guests.get_full_page_guest(&1).is_none());
    }
}
