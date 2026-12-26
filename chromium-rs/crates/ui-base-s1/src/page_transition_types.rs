// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/page_transition_types.{h,cc}`: the types of transitions
//! between pages.
//!
//! A transition is one core value plus zero or more qualifiers, stored as one
//! `i32`. The numbers are written to the history database, so they must not
//! change.
//!
//! The C++ deletes `==` and `!=` between `PageTransition` and integers, so that
//! qualifiers are not forgotten. Rust has no such deletion here: compare with
//! [`page_transition_core_type_is`] instead, or with
//! [`page_transition_type_including_qualifiers_is`] when the qualifiers matter.

use std::ops::{BitAnd, BitOr, Not};

/// `ui::PageTransition`: a core transition with its qualifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageTransition(i32);

impl PageTransition {
    /// The user got to this page by clicking a link on another page.
    pub const LINK: Self = Self(0);
    /// The user typed the URL in the URL bar, or made another explicit
    /// navigation.
    pub const TYPED: Self = Self(1);
    /// The user got to this page through a suggestion in the UI.
    pub const AUTO_BOOKMARK: Self = Self(2);
    /// A subframe navigation that the user did not request.
    pub const AUTO_SUBFRAME: Self = Self(3);
    /// A subframe navigation that the user requested. It creates a new entry
    /// in the back/forward list.
    pub const MANUAL_SUBFRAME: Self = Self(4);
    /// The user typed text that did not look like a URL, and picked a match.
    pub const GENERATED: Self = Self(5);
    /// A top-level navigation that the browser loads automatically.
    pub const AUTO_TOPLEVEL: Self = Self(6);
    /// The user submitted a form.
    pub const FORM_SUBMIT: Self = Self(7);
    /// The user reloaded the page. Session restore and undo tab close use this
    /// too.
    pub const RELOAD: Self = Self(8);
    /// A URL generated from a replaceable keyword other than the default search
    /// provider.
    pub const KEYWORD: Self = Self(9);
    /// A visit generated for a keyword.
    pub const KEYWORD_GENERATED: Self = Self(10);

    /// `PAGE_TRANSITION_FIRST`.
    pub const FIRST: Self = Self::LINK;
    /// `PAGE_TRANSITION_LAST_CORE`.
    pub const LAST_CORE: Self = Self::KEYWORD_GENERATED;
    /// `PAGE_TRANSITION_CORE_MASK`.
    pub const CORE_MASK: Self = Self(0xFF);

    /// The managed user was blocked from this URL.
    pub const BLOCKED: Self = Self(0x0080_0000);
    /// The user used the Forward or Back button.
    pub const FORWARD_BACK: Self = Self(0x0100_0000);
    /// The user used the address bar to trigger this navigation.
    pub const FROM_ADDRESS_BAR: Self = Self(0x0200_0000);
    /// The user is navigating to the home page.
    pub const HOME_PAGE: Self = Self(0x0400_0000);
    /// The transition came from an external application.
    pub const FROM_API: Self = Self(0x0800_0000);
    /// The beginning of a navigation chain.
    pub const CHAIN_START: Self = Self(0x1000_0000);
    /// The last transition in a redirect chain.
    pub const CHAIN_END: Self = Self(0x2000_0000);
    /// A redirect made by JavaScript or a meta refresh tag.
    pub const CLIENT_REDIRECT: Self = Self(0x4000_0000);
    /// A redirect sent by the server in HTTP headers.
    pub const SERVER_REDIRECT: Self = Self(i32::MIN);

    /// `PAGE_TRANSITION_IS_REDIRECT_MASK`.
    pub const IS_REDIRECT_MASK: Self = Self(Self::CLIENT_REDIRECT.0 | Self::SERVER_REDIRECT.0);
    /// `PAGE_TRANSITION_QUALIFIER_MASK`.
    pub const QUALIFIER_MASK: Self = Self(-256);
    /// Qualifiers that the renderer may not add unless the browser set them.
    pub const RENDERER_DISALLOWED_QUALIFIERS_MASK: Self = Self(
        Self::FORWARD_BACK.0
            | Self::FROM_ADDRESS_BAR.0
            | Self::HOME_PAGE.0
            | Self::FROM_API.0
            | Self::SERVER_REDIRECT.0,
    );

    /// The raw value of the transition.
    pub const fn bits(self) -> i32 {
        self.0
    }
}

impl BitOr for PageTransition {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for PageTransition {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for PageTransition {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// `PageTransitionCoreTypeIs`: compares two transitions, ignoring the
/// qualifiers. `rhs` must have no qualifiers. The C++ checks that with a
/// `CHECK` that is not fatal yet, so it is not checked here.
pub fn page_transition_core_type_is(lhs: PageTransition, rhs: PageTransition) -> bool {
    let rhs_core = page_transition_strip_qualifier(rhs);
    page_transition_type_including_qualifiers_is(page_transition_strip_qualifier(lhs), rhs_core)
}

/// `PageTransitionTypeIncludingQualifiersIs`: compares the whole value.
pub fn page_transition_type_including_qualifiers_is(
    lhs: PageTransition,
    rhs: PageTransition,
) -> bool {
    lhs.0 == rhs.0
}

/// `PageTransitionStripQualifier`: the core value without the qualifiers.
pub fn page_transition_strip_qualifier(transition: PageTransition) -> PageTransition {
    transition & !PageTransition::QUALIFIER_MASK
}

/// `IsValidPageTransitionType`: true if the core value is known. Use this on
/// values from outside before [`page_transition_from_int`].
pub fn is_valid_page_transition_type(transition: i32) -> bool {
    (transition & !PageTransition::QUALIFIER_MASK.0) <= PageTransition::LAST_CORE.0
}

/// `PageTransitionFromInt`. The C++ `CHECK`s that the value is valid. Here an
/// invalid value gives `None`.
pub fn page_transition_from_int(transition: i32) -> Option<PageTransition> {
    is_valid_page_transition_type(transition).then_some(PageTransition(transition))
}

/// `PageTransitionIsMainFrame`: true unless the transition is a subframe one.
pub fn page_transition_is_main_frame(transition: PageTransition) -> bool {
    !page_transition_core_type_is(transition, PageTransition::AUTO_SUBFRAME)
        && !page_transition_core_type_is(transition, PageTransition::MANUAL_SUBFRAME)
}

/// `PageTransitionIsRedirect`: true if either redirect bit is set.
pub fn page_transition_is_redirect(transition: PageTransition) -> bool {
    (transition & PageTransition::IS_REDIRECT_MASK).0 != 0
}

/// `PageTransitionIsNewNavigation`: true for a new navigation, not a return to
/// an entry that was already committed.
pub fn page_transition_is_new_navigation(transition: PageTransition) -> bool {
    (transition & PageTransition::FORWARD_BACK).0 == 0
        && !page_transition_core_type_is(transition, PageTransition::RELOAD)
}

/// `PageTransitionGetQualifier`: only the qualifier bits.
pub fn page_transition_get_qualifier(transition: PageTransition) -> PageTransition {
    transition & PageTransition::QUALIFIER_MASK
}

/// `PageTransitionIsWebTriggerable`: true if the web page can cause this
/// transition.
pub fn page_transition_is_web_triggerable(transition: PageTransition) -> bool {
    matches!(
        page_transition_strip_qualifier(transition),
        PageTransition::LINK
            | PageTransition::AUTO_SUBFRAME
            | PageTransition::MANUAL_SUBFRAME
            | PageTransition::FORM_SUBMIT
    )
}

/// `PageTransitionGetCoreTransitionString`: the name of the core value. The C++
/// `NOTREACHED` for an unknown value is an empty string here.
pub fn page_transition_get_core_transition_string(transition: PageTransition) -> &'static str {
    match page_transition_strip_qualifier(transition) {
        PageTransition::LINK => "link",
        PageTransition::TYPED => "typed",
        PageTransition::AUTO_BOOKMARK => "auto_bookmark",
        PageTransition::AUTO_SUBFRAME => "auto_subframe",
        PageTransition::MANUAL_SUBFRAME => "manual_subframe",
        PageTransition::GENERATED => "generated",
        PageTransition::AUTO_TOPLEVEL => "auto_toplevel",
        PageTransition::FORM_SUBMIT => "form_submit",
        PageTransition::RELOAD => "reload",
        PageTransition::KEYWORD => "keyword",
        PageTransition::KEYWORD_GENERATED => "keyword_generated",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_type_ignores_qualifiers() {
        let typed_with_qualifier = PageTransition::TYPED | PageTransition::FROM_ADDRESS_BAR;
        assert!(page_transition_core_type_is(
            typed_with_qualifier,
            PageTransition::TYPED
        ));
        assert!(!page_transition_type_including_qualifiers_is(
            typed_with_qualifier,
            PageTransition::TYPED
        ));
        assert!(!page_transition_core_type_is(
            PageTransition::LINK,
            PageTransition::TYPED
        ));
    }

    #[test]
    fn validity_and_from_int() {
        assert!(is_valid_page_transition_type(0));
        assert!(is_valid_page_transition_type(10));
        assert!(!is_valid_page_transition_type(11));
        assert!(is_valid_page_transition_type(
            PageTransition::FORM_SUBMIT.bits() | PageTransition::CHAIN_END.bits()
        ));
        assert_eq!(page_transition_from_int(8), Some(PageTransition::RELOAD));
        assert_eq!(page_transition_from_int(11), None);
    }

    #[test]
    fn main_frame_and_redirects() {
        assert!(page_transition_is_main_frame(PageTransition::LINK));
        assert!(!page_transition_is_main_frame(
            PageTransition::AUTO_SUBFRAME
        ));
        assert!(!page_transition_is_main_frame(
            PageTransition::MANUAL_SUBFRAME | PageTransition::CHAIN_START
        ));
        assert!(page_transition_is_redirect(PageTransition::SERVER_REDIRECT));
        assert!(page_transition_is_redirect(PageTransition::CLIENT_REDIRECT));
        assert!(!page_transition_is_redirect(PageTransition::LINK));
    }

    #[test]
    fn new_navigation_and_qualifier() {
        assert!(page_transition_is_new_navigation(PageTransition::LINK));
        assert!(!page_transition_is_new_navigation(PageTransition::RELOAD));
        assert!(!page_transition_is_new_navigation(
            PageTransition::LINK | PageTransition::FORWARD_BACK
        ));
        assert_eq!(
            page_transition_get_qualifier(PageTransition::TYPED | PageTransition::HOME_PAGE),
            PageTransition::HOME_PAGE
        );
    }

    #[test]
    fn web_triggerable_and_strings() {
        assert!(page_transition_is_web_triggerable(
            PageTransition::FORM_SUBMIT
        ));
        assert!(!page_transition_is_web_triggerable(PageTransition::TYPED));
        assert_eq!(
            page_transition_get_core_transition_string(
                PageTransition::KEYWORD_GENERATED | PageTransition::FROM_API
            ),
            "keyword_generated"
        );
        assert_eq!(
            page_transition_get_core_transition_string(PageTransition::GENERATED),
            "generated"
        );
    }
}
