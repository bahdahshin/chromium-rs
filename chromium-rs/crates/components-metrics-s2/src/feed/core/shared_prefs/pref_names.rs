// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/shared_prefs/pref_names.{h,cc}`. These prefs
//! are shared by the Feed and Zine (ntp_snippets).

use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `feed::prefs::kEnableSnippets`.
pub const ENABLE_SNIPPETS: &str = "ntp_snippets.enable";

/// `feed::prefs::kArticlesListVisible`: a boolean pref set to true if Feed
/// articles are visible.
pub const ARTICLES_LIST_VISIBLE: &str = "ntp_snippets.list_visible";

/// `feed::prefs::kArticlesListVisibleOnPhone`: the phone version of
/// [`ARTICLES_LIST_VISIBLE`]. It is an inline constant in the C++ header and is
/// not registered by `register_feed_shared_profile_prefs`.
pub const ARTICLES_LIST_VISIBLE_ON_PHONE: &str = "ntp_snippets.list_visible_on_phone";

/// `feed::prefs::kArticlesListVisibleOnTablet`: the tablet version of
/// [`ARTICLES_LIST_VISIBLE`]. It is an inline constant in the C++ header and is
/// not registered by `register_feed_shared_profile_prefs`.
pub const ARTICLES_LIST_VISIBLE_ON_TABLET: &str = "ntp_snippets.list_visible_on_tablet";

/// `feed::prefs::kEnableSnippetsByDse`: a boolean pref set to true if swapping
/// out the NTP is not enabled or if the default search engine is Google.
pub const ENABLE_SNIPPETS_BY_DSE: &str = "ntp_snippets_by_dse.enable";

/// `feed::prefs::RegisterFeedSharedProfilePrefs`.
pub fn register_feed_shared_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(ENABLE_SNIPPETS, true, 0);
    registry.register_boolean_pref(ARTICLES_LIST_VISIBLE, true, 0);
    registry.register_boolean_pref(ENABLE_SNIPPETS_BY_DSE, true, 0);
}
