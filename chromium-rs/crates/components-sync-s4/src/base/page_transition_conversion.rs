// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/page_transition_conversion.h` and `.cc`.

use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_PageTransition as SyncPageTransition;
use ui_base_s1::page_transition_types::{page_transition_strip_qualifier, PageTransition};

/// Converts a `ui::PageTransition` to the sync protocol enum. The qualifiers
/// are removed first.
///
/// Returns `None` for a value that has no core type. The C++ reaches
/// `NOTREACHED()` there.
pub fn to_sync_page_transition(transition_type: PageTransition) -> Option<SyncPageTransition> {
    let core = page_transition_strip_qualifier(transition_type);
    if core == PageTransition::LINK {
        Some(SyncPageTransition::LINK)
    } else if core == PageTransition::TYPED {
        Some(SyncPageTransition::TYPED)
    } else if core == PageTransition::AUTO_BOOKMARK {
        Some(SyncPageTransition::AUTO_BOOKMARK)
    } else if core == PageTransition::AUTO_SUBFRAME {
        Some(SyncPageTransition::AUTO_SUBFRAME)
    } else if core == PageTransition::MANUAL_SUBFRAME {
        Some(SyncPageTransition::MANUAL_SUBFRAME)
    } else if core == PageTransition::GENERATED {
        Some(SyncPageTransition::GENERATED)
    } else if core == PageTransition::AUTO_TOPLEVEL {
        Some(SyncPageTransition::AUTO_TOPLEVEL)
    } else if core == PageTransition::FORM_SUBMIT {
        Some(SyncPageTransition::FORM_SUBMIT)
    } else if core == PageTransition::RELOAD {
        Some(SyncPageTransition::RELOAD)
    } else if core == PageTransition::KEYWORD {
        Some(SyncPageTransition::KEYWORD)
    } else if core == PageTransition::KEYWORD_GENERATED {
        Some(SyncPageTransition::KEYWORD_GENERATED)
    } else {
        None
    }
}

/// Converts a sync protocol enum to a `ui::PageTransition`. An unknown value
/// gives `LINK`.
pub fn from_sync_page_transition(transition_type: SyncPageTransition) -> PageTransition {
    match transition_type {
        SyncPageTransition::LINK => PageTransition::LINK,
        SyncPageTransition::TYPED => PageTransition::TYPED,
        SyncPageTransition::AUTO_BOOKMARK => PageTransition::AUTO_BOOKMARK,
        SyncPageTransition::AUTO_SUBFRAME => PageTransition::AUTO_SUBFRAME,
        SyncPageTransition::MANUAL_SUBFRAME => PageTransition::MANUAL_SUBFRAME,
        SyncPageTransition::GENERATED => PageTransition::GENERATED,
        SyncPageTransition::AUTO_TOPLEVEL => PageTransition::AUTO_TOPLEVEL,
        SyncPageTransition::FORM_SUBMIT => PageTransition::FORM_SUBMIT,
        SyncPageTransition::RELOAD => PageTransition::RELOAD,
        SyncPageTransition::KEYWORD => PageTransition::KEYWORD,
        SyncPageTransition::KEYWORD_GENERATED => PageTransition::KEYWORD_GENERATED,
        _ => PageTransition::LINK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s1::page_transition_types::{
        page_transition_from_int, page_transition_type_including_qualifiers_is,
    };

    #[test]
    fn roundtrip() {
        for transition_int in PageTransition::FIRST.bits()..=PageTransition::LAST_CORE.bits() {
            let transition = page_transition_from_int(transition_int).expect("core value");
            let sync_transition = to_sync_page_transition(transition).expect("core value");
            let recovered_transition = from_sync_page_transition(sync_transition);
            // Converting to sync's format and back should be lossless.
            assert!(page_transition_type_including_qualifiers_is(
                transition,
                recovered_transition
            ));
        }
    }

    #[test]
    fn strips_qualifiers() {
        // A transition with a bunch of qualifiers.
        let transition = page_transition_from_int(
            (PageTransition::TYPED
                | PageTransition::CHAIN_START
                | PageTransition::CHAIN_END
                | PageTransition::CLIENT_REDIRECT
                | PageTransition::FORWARD_BACK)
                .bits(),
        )
        .expect("valid");
        // Converting to sync's format should work, but strip all the qualifiers.
        assert_eq!(
            to_sync_page_transition(transition),
            Some(SyncPageTransition::TYPED)
        );
    }
}
